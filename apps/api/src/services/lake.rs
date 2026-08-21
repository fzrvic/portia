use super::{
    object_storage,
    raw::{raw_dir, ROOT},
};
use crate::repositories::RawFile;
use duckdb::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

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

fn lake_table_exists_query() -> &'static str {
    // DuckLake does not expose an information_schema under the attached
    // database on all supported DuckDB versions. duckdb_tables() is stable
    // across those versions and still identifies the attached catalog.
    "SELECT EXISTS(SELECT 1 FROM duckdb_tables() WHERE database_name='lake' AND schema_name='main' AND table_name=?)"
}

// Commands (Write Side)
pub fn attach_lake(connection: &Connection, workspace_id: Uuid) -> Result<(), String> {
    let catalog = lake_catalog(workspace_id);
    let remote_storage = object_storage::configure_duckdb(connection)?;
    let data = remote_storage
        .as_ref()
        .map(|config| config.data_url(workspace_id))
        .unwrap_or_else(|| lake_data(workspace_id).display().to_string());
    if let Some(parent) = catalog.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if remote_storage.is_none() {
        fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    }
    connection
        .execute_batch("LOAD ducklake;")
        .map_err(|e| format!("DuckLake extension is unavailable: {e}"))?;
    connection
        .execute_batch(&format!(
            "ATTACH 'ducklake:{}' AS lake (DATA_PATH {});",
            catalog.display(),
            quote(&data)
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

pub fn import_dbt_relation(
    workspace_id: Uuid,
    database_path: &Path,
    relation_name: &str,
    lake_table_name: &str,
    run_id: Uuid,
) -> Result<DbtLakePromotion, String> {
    let temporary_parquet =
        std::env::temp_dir().join(format!("learnsql-dbt-{}.parquet", Uuid::new_v4()));
    let source = Connection::open(database_path).map_err(|error| error.to_string())?;
    source
        .execute_batch(&format!(
            "COPY {} TO {} (FORMAT PARQUET);",
            sql_name(relation_name)?,
            quote(&temporary_parquet.display().to_string())
        ))
        .map_err(|error| error.to_string())?;
    drop(source);
    let lake = Connection::open_in_memory().map_err(|error| error.to_string())?;
    attach_lake(&lake, workspace_id)?;
    let name = sql_name(lake_table_name)?;
    let backup_name = format!("__dbt_backup_{}_{}", lake_table_name, run_id.simple());
    let backup = sql_name(&backup_name)?;
    let has_existing: bool = lake
        .query_row(
            lake_table_exists_query(),
            [lake_table_name],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if has_existing {
        lake.execute_batch(&format!(
            "CREATE TABLE lake.main.{backup} AS SELECT * FROM lake.main.{name};"
        ))
        .map_err(|error| error.to_string())?;
    }
    if let Err(error) = lake.execute_batch(&format!(
        "CREATE OR REPLACE TABLE lake.main.{name} AS SELECT * FROM read_parquet({});",
        quote(&temporary_parquet.display().to_string())
    )) {
        if has_existing {
            let _ = lake.execute_batch(&format!("DROP TABLE IF EXISTS lake.main.{backup};"));
        }
        return Err(error.to_string());
    }
    let (_, count, schema, _) = table_details(&lake, &name, Some(relation_name.to_string()))?;
    let _ = std::fs::remove_file(temporary_parquet);
    Ok(DbtLakePromotion {
        row_count: count,
        schema_json: schema,
        backup_table_name: has_existing.then_some(backup_name),
    })
}

pub struct DbtLakePromotion {
    pub row_count: i64,
    pub schema_json: serde_json::Value,
    pub backup_table_name: Option<String>,
}

pub fn finalize_dbt_promotion(
    workspace_id: Uuid,
    backup_table_name: Option<&str>,
) -> Result<(), String> {
    let Some(backup_table_name) = backup_table_name else {
        return Ok(());
    };
    let lake = Connection::open_in_memory().map_err(|error| error.to_string())?;
    attach_lake(&lake, workspace_id)?;
    lake.execute_batch(&format!(
        "DROP TABLE IF EXISTS lake.main.{};",
        sql_name(backup_table_name)?
    ))
    .map_err(|error| error.to_string())
}

pub fn rollback_dbt_promotion(
    workspace_id: Uuid,
    lake_table_name: &str,
    backup_table_name: Option<&str>,
) -> Result<(), String> {
    let lake = Connection::open_in_memory().map_err(|error| error.to_string())?;
    attach_lake(&lake, workspace_id)?;
    let table = sql_name(lake_table_name)?;
    let Some(backup_table_name) = backup_table_name else {
        return lake
            .execute_batch(&format!("DROP TABLE IF EXISTS lake.main.{table};"))
            .map_err(|error| error.to_string());
    };
    let backup = sql_name(backup_table_name)?;
    lake.execute_batch(&format!(
        "DROP TABLE IF EXISTS lake.main.{table}; ALTER TABLE lake.main.{backup} RENAME TO {table};"
    ))
    .map_err(|error| error.to_string())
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
    use super::{export_query_to_parquet, lake_table_exists_query};

    #[test]
    fn dbt_promotion_uses_duckdb_catalog_for_attached_lake_tables() {
        let query = lake_table_exists_query();

        assert!(query.contains("duckdb_tables()"));
        assert!(query.contains("database_name='lake'"));
        assert!(!query.contains("information_schema"));
    }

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
