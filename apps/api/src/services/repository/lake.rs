use std::fs;
use std::path::{Path, PathBuf};
use sqlx::PgPool;
use uuid::Uuid;
use duckdb::Connection;
use crate::models::{LakeTable, RawFile};
use super::raw::{ROOT, raw_dir};

pub fn lake_catalog(workspace_id: Uuid) -> PathBuf {
    PathBuf::from(ROOT)
        .join("lake")
        .join(workspace_id.to_string())
        .join("catalog.duckdb")
}

pub fn lake_data(workspace_id: Uuid) -> PathBuf {
    PathBuf::from(ROOT)
        .join("lake")
        .join(workspace_id.to_string())
        .join("data")
}

pub fn environment_db_path(environment_id: Uuid, provider: &str) -> Result<PathBuf, String> {
    match provider {
        "DUCKDB" => Ok(PathBuf::from(ROOT)
            .join("environments")
            .join(format!("{environment_id}.duckdb"))),
        "SQLITE" => Ok(PathBuf::from(ROOT)
            .join("environments")
            .join(format!("{environment_id}.sqlite"))),
        _ => Err("Unsupported environment provider".to_string()),
    }
}

pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

pub fn sql_name(name: &str) -> Result<String, String> {
    let cleaned = name
        .trim()
        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "_");
    (!cleaned.is_empty() && cleaned.len() <= 255)
        .then_some(format!("\"{}\"", cleaned.replace('"', "\"\"")))
        .ok_or_else(|| "Invalid lake table name".to_string())
}

pub fn normalized_lake_table_name(name: &str) -> Result<String, String> {
    sql_name(name).map(|name| name.trim_matches('"').to_string())
}

// Queries (Read Side)
#[async_trait::async_trait]
pub trait LakeRepository: Send + Sync {
    async fn list_lake_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTable>, sqlx::Error>;
    async fn find_lake_table(&self, workspace_id: Uuid, table_id: Uuid) -> Result<Option<LakeTable>, sqlx::Error>;
    async fn lake_table_name_exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, sqlx::Error>;
    async fn create_lake_table_from_query_parquet(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        file_id: Uuid,
        table_name: String,
        parquet_path_str: String,
        execution_id: Uuid,
        file_size: i64,
        source_table_name: Option<String>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, sqlx::Error>;
    async fn cleanup_query_table(&self, workspace_id: Uuid, asset_id: Uuid, table_name: &str) -> Result<(), sqlx::Error>;
    async fn delete_lake_table(&self, workspace_id: Uuid, table_id: Uuid) -> Result<Result<(), String>, sqlx::Error>;
    async fn get_completed_query_execution_info(&self, workspace_id: Uuid, execution_id: Uuid) -> Result<Option<(String, String, String, Option<Uuid>)>, sqlx::Error>;
    async fn verify_lake_tables_exist(&self, workspace_id: Uuid, table_ids: &[Uuid]) -> Result<bool, sqlx::Error>;
}

#[derive(Clone)]
pub struct PostgresLakeRepository {
    pool: PgPool,
}

impl PostgresLakeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl LakeRepository for PostgresLakeRepository {
    async fn list_lake_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTable>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM lake_tables WHERE workspace_id = $1 ORDER BY name")
            .bind(workspace_id)
            .fetch_all(&self.pool)
            .await
    }

    async fn find_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTable>, sqlx::Error> {
        sqlx::query_as::<_, LakeTable>(
            "SELECT * FROM lake_tables WHERE id = $1 AND workspace_id = $2"
        )
        .bind(table_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn verify_lake_tables_exist(
        &self,
        workspace_id: Uuid,
        table_ids: &[Uuid],
    ) -> Result<bool, sqlx::Error> {
        if table_ids.is_empty() {
            return Ok(true);
        }
        let found: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM lake_tables WHERE workspace_id = $1 AND id = ANY($2)"
        )
        .bind(workspace_id)
        .bind(table_ids)
        .fetch_one(&self.pool)
        .await?;
        Ok(found == table_ids.len() as i64)
    }

    async fn lake_table_name_exists(
        &self,
        workspace_id: Uuid,
        name: &str,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lake_tables WHERE workspace_id = $1 AND name = $2)")
            .bind(workspace_id)
            .bind(name)
            .fetch_one(&self.pool)
            .await
    }

    async fn create_lake_table_from_query_parquet(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        file_id: Uuid,
        table_name: String,
        parquet_path_str: String,
        execution_id: Uuid,
        file_size: i64,
        source_table_name: Option<String>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO raw_assets (id, workspace_id, name, description, source_type, original_path, metadata) VALUES ($1, $2, $3, $4, 'QUERY', $5, $6)"
        )
        .bind(asset_id)
        .bind(workspace_id)
        .bind(&table_name)
        .bind(Some("Created from a completed SQL query"))
        .bind(&parquet_path_str)
        .bind(serde_json::json!({"execution_id": execution_id}))
        .execute(&mut *transaction)
        .await?;

        sqlx::query(
            "INSERT INTO raw_files (id, raw_asset_id, relative_path, format, size_bytes) VALUES ($1, $2, $3, 'PARQUET', $4)"
        )
        .bind(file_id)
        .bind(asset_id)
        .bind(format!("{table_name}.parquet"))
        .bind(file_size)
        .execute(&mut *transaction)
        .await?;

        let lake_table = sqlx::query_as::<_, LakeTable>(
            "INSERT INTO lake_tables (workspace_id, raw_file_id, source_table_name, name, row_count, schema_json) VALUES ($1,$2,$3,$4,$5,$6) RETURNING *"
        )
        .bind(workspace_id)
        .bind(file_id)
        .bind(source_table_name)
        .bind(table_name)
        .bind(row_count)
        .bind(schema_json)
        .fetch_one(&mut *transaction)
        .await?;

        transaction.commit().await?;
        Ok(lake_table)
    }

    async fn cleanup_query_table(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        table_name: &str,
    ) -> Result<(), sqlx::Error> {
        let _ = sqlx::query("DELETE FROM lake_tables WHERE workspace_id=$1 AND name=$2")
            .bind(workspace_id)
            .bind(table_name)
            .execute(&self.pool)
            .await?;
        let _ = sqlx::query("DELETE FROM raw_assets WHERE id=$1")
            .bind(asset_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn delete_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<(), String>, sqlx::Error> {
        let is_referenced = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM repository_dataset_tables dt JOIN repository_datasets d ON d.id=dt.dataset_id WHERE d.workspace_id=$1 AND dt.lake_table_id=$2)"
        )
        .bind(workspace_id)
        .bind(table_id)
        .fetch_one(&self.pool)
        .await?;

        if is_referenced {
            return Ok(Err("Lake table is used by a repository dataset".to_string()));
        }

        sqlx::query("DELETE FROM lake_tables WHERE id = $1")
            .bind(table_id)
            .execute(&self.pool)
            .await?;

        Ok(Ok(()))
    }

    async fn get_completed_query_execution_info(
        &self,
        workspace_id: Uuid,
        execution_id: Uuid,
    ) -> Result<Option<(String, String, String, Option<Uuid>)>, sqlx::Error> {
        sqlx::query_as(
            "SELECT sql_text,status,purpose,environment_id FROM query_executions WHERE id = $1 AND workspace_id = $2"
        )
        .bind(execution_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
    }
}

// Commands (Write Side)
pub fn attach_lake(connection: &Connection, workspace_id: Uuid) -> Result<(), String> {
    let catalog = lake_catalog(workspace_id);
    let data = lake_data(workspace_id);
    if let Some(parent) = catalog.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    connection
        .execute_batch("LOAD ducklake;")
        .map_err(|e| format!("DuckLake extension is unavailable: {e}"))?;
    connection
        .execute_batch(&format!(
            "ATTACH 'ducklake:{}' AS lake (DATA_PATH {});",
            catalog.display(),
            quote(&data.display().to_string())
        ))
        .map_err(|e| e.to_string())
}

pub fn drop_lake_table(workspace_id: Uuid, name: &str) -> Result<(), String> {
    let connection = Connection::open_in_memory().map_err(|e| e.to_string())?;
    attach_lake(&connection, workspace_id)?;
    connection
        .execute_batch(&format!(
            "DROP TABLE IF EXISTS lake.main.\"{}\";",
            name.replace('"', "\"\"")
        ))
        .map_err(|e| e.to_string())
}

pub fn import_file(
    workspace_id: Uuid,
    file: &RawFile,
    requested_name: &str,
) -> Result<Vec<(String, i64, serde_json::Value, Option<String>)>, String> {
    let path = raw_dir(file.raw_asset_id)
        .join("files")
        .join(&file.relative_path);
    let connection = Connection::open_in_memory().map_err(|e| e.to_string())?;
    attach_lake(&connection, workspace_id)?;
    match file.format.as_str() {
        "CSV" => import_duckdb_file(&connection, &path, requested_name, "read_csv_auto"),
        "JSONL" => import_duckdb_file(&connection, &path, requested_name, "read_json_auto"),
        "PARQUET" => import_duckdb_file(&connection, &path, requested_name, "read_parquet"),
        "SQLITE" => import_sqlite(&connection, &path, requested_name),
        _ => Err("Unsupported raw file format".to_string()),
    }
}

fn import_duckdb_file(
    connection: &Connection,
    path: &Path,
    name: &str,
    function: &str,
) -> Result<Vec<(String, i64, serde_json::Value, Option<String>)>, String> {
    let name = sql_name(name)?;
    connection
        .execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS lake.main.{name} AS SELECT * FROM {function}({});",
            quote(&path.display().to_string())
        ))
        .map_err(|e| e.to_string())?;
    table_details(connection, &name, None).map(|detail| vec![detail])
}

fn import_sqlite(
    connection: &Connection,
    path: &Path,
    name: &str,
) -> Result<Vec<(String, i64, serde_json::Value, Option<String>)>, String> {
    let source =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
    let names = source
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    drop(source);
    connection
        .execute_batch("LOAD sqlite;")
        .map_err(|e| format!("SQLite extension is unavailable: {e}"))?;
    connection
        .execute_batch(&format!(
            "ATTACH {} AS source (TYPE SQLITE);",
            quote(&path.display().to_string())
        ))
        .map_err(|e| e.to_string())?;
    let mut imported = Vec::new();
    for source_name in names {
        let target_name = if name.is_empty() {
            source_name.clone()
        } else {
            format!("{}_{}", name, source_name)
        };
        let target_name = sql_name(&target_name)?;
        let source_name_quoted = format!("\"{}\"", source_name.replace('"', "\"\""));
        connection.execute_batch(&format!("CREATE TABLE IF NOT EXISTS lake.main.{target_name} AS SELECT * FROM source.{source_name_quoted};")).map_err(|e| e.to_string())?;
        imported.push(table_details(connection, &target_name, Some(source_name))?);
    }
    connection
        .execute_batch("DETACH source;")
        .map_err(|e| e.to_string())?;
    Ok(imported)
}

fn table_details(
    connection: &Connection,
    name: &str,
    source: Option<String>,
) -> Result<(String, i64, serde_json::Value, Option<String>), String> {
    let count = connection
        .query_row(&format!("SELECT COUNT(*) FROM lake.main.{name}"), [], |r| {
            r.get(0)
        })
        .map_err(|e| e.to_string())?;
    let mut statement = connection
        .prepare(&format!("DESCRIBE lake.main.{name}"))
        .map_err(|e| e.to_string())?;
    let schema = statement
        .query_map([], |r| {
            Ok(serde_json::json!({"name": r.get::<_, String>(0)?, "type": r.get::<_, String>(1)?}))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok((
        name.trim_matches('"').to_string(),
        count,
        serde_json::Value::Array(schema),
        source,
    ))
}

pub fn export_query_to_parquet(
    provider: &str,
    db_path: &Path,
    sql: &str,
    parquet_path: &Path,
) -> Result<(), String> {
    if !db_path.is_file() {
        return Err(format!(
            "Environment database file not found: {}",
            db_path.display()
        ));
    }
    if let Some(parent) = parquet_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let connection = Connection::open_in_memory().map_err(|e| e.to_string())?;
    match provider {
        "DUCKDB" => connection
            .execute_batch(&format!(
                "ATTACH {} AS selected_environment (READ_ONLY);",
                quote(&db_path.display().to_string())
            ))
            .map_err(|e| e.to_string())?,
        "SQLITE" => {
            connection
                .execute_batch("LOAD sqlite;")
                .map_err(|e| format!("SQLite extension is unavailable: {e}"))?;
            connection
                .execute_batch(&format!(
                    "ATTACH {} AS selected_environment (TYPE SQLITE, READ_ONLY);",
                    quote(&db_path.display().to_string())
                ))
                .map_err(|e| e.to_string())?;
        }
        _ => return Err(format!("Unsupported environment provider: {provider}")),
    }
    connection
        .execute_batch("USE selected_environment;")
        .map_err(|e| e.to_string())?;

    let sql = sql.trim().trim_end_matches(';').trim();
    if sql.is_empty() {
        return Err("The completed query has no SQL text".to_string());
    }
    connection
        .execute_batch(&format!(
            "COPY ({sql}) TO {} (FORMAT PARQUET);",
            quote(&parquet_path.display().to_string())
        ))
        .map_err(|e| format!("Unable to export this query as a table: {e}"))
}



#[cfg(test)]
mod tests {
    use super::export_query_to_parquet;

    #[test]
    fn exports_queries_from_duckdb_and_sqlite_environments() {
        let directory =
            std::env::temp_dir().join(format!("learnsql-query-export-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();

        let duckdb_path = directory.join("source.duckdb");
        let duckdb = duckdb::Connection::open(&duckdb_path).unwrap();
        duckdb
            .execute_batch(
                "CREATE SCHEMA diabetes; CREATE TABLE diabetes.indicators AS SELECT 1 AS id, 'yes' AS label;",
            )
            .unwrap();
        drop(duckdb);
        let duckdb_parquet = directory.join("duckdb.parquet");
        export_query_to_parquet(
            "DUCKDB",
            &duckdb_path,
            "SELECT * FROM diabetes.indicators;",
            &duckdb_parquet,
        )
        .unwrap();

        let sqlite_path = directory.join("source.sqlite");
        let sqlite = rusqlite::Connection::open(&sqlite_path).unwrap();
        sqlite
            .execute_batch("CREATE TABLE diabetes__indicators (id INTEGER, label TEXT); INSERT INTO diabetes__indicators VALUES (2, 'no');")
            .unwrap();
        drop(sqlite);
        let sqlite_parquet = directory.join("sqlite.parquet");
        export_query_to_parquet(
            "SQLITE",
            &sqlite_path,
            "SELECT * FROM \"diabetes__indicators\";",
            &sqlite_parquet,
        )
        .unwrap();

        let check = duckdb::Connection::open_in_memory().unwrap();
        let duckdb_id: i64 = check
            .query_row(
                &format!(
                    "SELECT id FROM read_parquet('{}')",
                    duckdb_parquet.display()
                ),
                [],
                |row| row.get(0),
            )
            .unwrap();
        let sqlite_id: i64 = check
            .query_row(
                &format!(
                    "SELECT id FROM read_parquet('{}')",
                    sqlite_parquet.display()
                ),
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!((duckdb_id, sqlite_id), (1, 2));

        std::fs::remove_dir_all(directory).unwrap();
    }
}
