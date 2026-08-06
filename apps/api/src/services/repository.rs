use std::{
    fs,
    path::{Path, PathBuf},
};

use duckdb::Connection;
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::{
    DatasetReconciliationJob, LakeImportJob, LakeTable, RawAsset, RawFile, RepositoryDataset,
};

pub const MAX_UPLOAD_BYTES: usize = 1024 * 1024 * 1024;
const ROOT: &str = "./data/env_storage/repository";

pub fn raw_dir(asset_id: Uuid) -> PathBuf {
    PathBuf::from(ROOT).join("raw").join(asset_id.to_string())
}
pub fn original_path(asset_id: Uuid, name: &str) -> Result<PathBuf, String> {
    Ok(raw_dir(asset_id).join("original").join(safe_name(name)?))
}
pub fn lake_catalog(workspace_id: Uuid) -> PathBuf {
    PathBuf::from(ROOT)
        .join("lake")
        .join(workspace_id.to_string())
        .join("catalog.ducklake")
}
pub fn lake_data(workspace_id: Uuid) -> PathBuf {
    PathBuf::from(ROOT)
        .join("lake")
        .join(workspace_id.to_string())
        .join("data")
}
pub fn environment_db_path(environment_id: Uuid, provider: &str) -> Result<PathBuf, String> {
    let ext = match provider {
        "DUCKDB" => "duckdb",
        "SQLITE" => "sqlite",
        _ => return Err("Unsupported environment provider".to_string()),
    };
    Ok(PathBuf::from(ROOT)
        .join("environments")
        .join(environment_id.to_string())
        .join(format!("database.{ext}")))
}
pub fn safe_name(name: &str) -> Result<&str, String> {
    (!name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != "..")
        .then_some(name)
        .ok_or_else(|| "Invalid file name".to_string())
}

pub fn format_for(path: &Path) -> Option<&'static str> {
    match path
        .extension()?
        .to_string_lossy()
        .to_ascii_lowercase()
        .as_str()
    {
        "csv" => Some("CSV"),
        "jsonl" | "ndjson" => Some("JSONL"),
        "parquet" => Some("PARQUET"),
        "sqlite" | "sqlite3" | "db" => Some("SQLITE"),
        _ => None,
    }
}

pub async fn list_assets(pool: &PgPool, workspace_id: Uuid) -> Result<Vec<RawAsset>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM raw_assets WHERE workspace_id = $1 ORDER BY created_at DESC")
        .bind(workspace_id)
        .fetch_all(pool)
        .await
}
pub async fn list_files(pool: &PgPool, asset_id: Uuid) -> Result<Vec<RawFile>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM raw_files WHERE raw_asset_id = $1 ORDER BY relative_path")
        .bind(asset_id)
        .fetch_all(pool)
        .await
}
pub async fn list_lake_tables(
    pool: &PgPool,
    workspace_id: Uuid,
) -> Result<Vec<LakeTable>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM lake_tables WHERE workspace_id = $1 ORDER BY name")
        .bind(workspace_id)
        .fetch_all(pool)
        .await
}
pub async fn list_repository_datasets(
    pool: &PgPool,
    workspace_id: Uuid,
) -> Result<Vec<RepositoryDataset>, sqlx::Error> {
    sqlx::query_as("SELECT d.id,d.workspace_id,d.name,d.description,COALESCE(array_agg(dt.lake_table_id ORDER BY lt.name) FILTER (WHERE dt.lake_table_id IS NOT NULL), ARRAY[]::uuid[]) AS table_ids,d.created_at FROM repository_datasets d LEFT JOIN repository_dataset_tables dt ON dt.dataset_id=d.id LEFT JOIN lake_tables lt ON lt.id=dt.lake_table_id WHERE d.workspace_id=$1 GROUP BY d.id ORDER BY d.created_at DESC")
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}
pub fn discover_raw_files(asset_id: Uuid) -> Result<Vec<(String, String, i64)>, String> {
    let root = raw_dir(asset_id).join("files");
    let mut found = Vec::new();
    walk_files(&root, &root, &mut found)?;
    Ok(found)
}
fn walk_files(
    root: &Path,
    dir: &Path,
    found: &mut Vec<(String, String, i64)>,
) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            walk_files(root, &path, found)?;
            continue;
        }
        if let Some(format) = format_for(&path) {
            let relative = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .to_string();
            found.push((
                relative,
                format.to_string(),
                entry.metadata().map_err(|e| e.to_string())?.len() as i64,
            ));
        }
    }
    Ok(())
}

pub fn unpack_or_copy(asset_id: Uuid, original: &Path) -> Result<(), String> {
    let files = raw_dir(asset_id).join("files");
    fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    if original
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        let archive = fs::File::open(original).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(archive).map_err(|e| format!("Invalid ZIP: {e}"))?;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            let enclosed = entry
                .enclosed_name()
                .ok_or_else(|| "ZIP contains an unsafe path".to_string())?
                .to_owned();
            if entry.is_dir() {
                continue;
            }
            let destination = files.join(enclosed);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut output = fs::File::create(destination).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
        }
    } else {
        let destination = files.join(safe_name(
            original
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| "Invalid file name".to_string())?,
        )?);
        fs::copy(original, destination).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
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
fn sql_name(name: &str) -> Result<String, String> {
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

pub fn provision_empty_environment(environment_id: Uuid, provider: &str) -> Result<String, String> {
    let path = environment_db_path(environment_id, provider)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if !path.exists() {
        match provider {
            "DUCKDB" => {
                Connection::open(&path).map_err(|e| e.to_string())?;
            }
            "SQLITE" => {
                rusqlite::Connection::open(&path).map_err(|e| e.to_string())?;
            }
            _ => return Err("Unsupported environment provider".to_string()),
        };
    }
    Ok(path.to_string_lossy().to_string())
}
pub fn remove_legacy_warehouse_files() -> Result<(), String> {
    let path = PathBuf::from(ROOT).join("warehouse");
    if path.exists() {
        fs::remove_dir_all(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn build_reconciled_database(
    workspace_id: Uuid,
    environment_id: Uuid,
    provider: &str,
    memberships: &[(String, String)],
) -> Result<PathBuf, String> {
    let target_path = environment_db_path(environment_id, provider)?;
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temporary = target_path.with_extension(format!("{}.staged", uuid::Uuid::new_v4()));
    let connection = Connection::open_in_memory().map_err(|e| e.to_string())?;
    attach_lake(&connection, workspace_id)?;
    match provider {
        "DUCKDB" => connection
            .execute_batch(&format!(
                "ATTACH {} AS target;",
                quote(&temporary.display().to_string())
            ))
            .map_err(|e| e.to_string())?,
        "SQLITE" => {
            connection
                .execute_batch("LOAD sqlite;")
                .map_err(|e| format!("SQLite extension is unavailable: {e}"))?;
            connection
                .execute_batch(&format!(
                    "ATTACH {} AS target (TYPE SQLITE);",
                    quote(&temporary.display().to_string())
                ))
                .map_err(|e| e.to_string())?;
        }
        _ => return Err("Unsupported environment provider".to_string()),
    }
    for (dataset, table) in memberships {
        let dataset = sql_name(dataset)?;
        let table = sql_name(table)?;
        let destination = match provider {
            "DUCKDB" => format!("CREATE SCHEMA IF NOT EXISTS target.{dataset}; CREATE TABLE target.{dataset}.{table} AS SELECT * FROM lake.main.{table};"),
            "SQLITE" => {
                let flat = sql_name(&format!("{}__{}", dataset.trim_matches('"'), table.trim_matches('"')))?;
                format!("CREATE TABLE target.main.{flat} AS SELECT * FROM lake.main.{table};")
            }
            _ => unreachable!(),
        };
        connection
            .execute_batch(&destination)
            .map_err(|e| e.to_string())?;
    }
    drop(connection);
    Ok(temporary)
}

pub async fn create_raw_asset(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    name: String,
    description: Option<String>,
    original_path: String,
    files: Vec<(String, String, i64)>,
) -> Result<RawAsset, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let asset = sqlx::query_as::<_, RawAsset>(
        "INSERT INTO raw_assets (id, workspace_id, name, description, source_type, original_path, metadata) VALUES ($1, $2, $3, $4, 'UPLOAD', $5, '{}'::jsonb) RETURNING *"
    )
    .bind(id)
    .bind(workspace_id)
    .bind(name)
    .bind(description)
    .bind(original_path)
    .fetch_one(&mut *tx)
    .await?;

    for (relative_path, format, size_bytes) in files {
        sqlx::query(
            "INSERT INTO raw_files (raw_asset_id, relative_path, format, size_bytes) VALUES ($1, $2, $3, $4)"
        )
        .bind(id)
        .bind(relative_path)
        .bind(format)
        .bind(size_bytes)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(asset)
}

pub async fn delete_raw_asset(
    pool: &PgPool,
    workspace_id: Uuid,
    asset_id: Uuid,
) -> Result<Result<(), String>, sqlx::Error> {
    let referenced_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM lake_tables lt JOIN raw_files rf ON rf.id = lt.raw_file_id WHERE rf.raw_asset_id = $1"
    )
    .bind(asset_id)
    .fetch_one(pool)
    .await?;

    if referenced_count > 0 {
        return Ok(Err("Cannot delete asset because its files are still in the data lake".to_string()));
    }

    sqlx::query("DELETE FROM raw_assets WHERE id = $1")
        .bind(asset_id)
        .execute(pool)
        .await?;

    Ok(Ok(()))
}

pub async fn get_raw_files_by_ids(
    pool: &PgPool,
    workspace_id: Uuid,
    file_ids: &[Uuid],
) -> Result<Vec<RawFile>, sqlx::Error> {
    sqlx::query_as::<_, RawFile>(
        "SELECT rf.* FROM raw_files rf JOIN raw_assets ra ON ra.id = rf.raw_asset_id WHERE ra.workspace_id = $1 AND rf.id = ANY($2)"
    )
    .bind(workspace_id)
    .bind(file_ids)
    .fetch_all(pool)
    .await
}

pub async fn create_lake_import_job(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    workflow_id: String,
    raw_file_ids: Vec<Uuid>,
    table_names: Vec<String>,
) -> Result<LakeImportJob, sqlx::Error> {
    sqlx::query_as::<_, LakeImportJob>(
        "INSERT INTO lake_import_jobs (id, workspace_id, workflow_id, raw_file_ids, table_names) VALUES ($1, $2, $3, $4, $5) RETURNING *"
    )
    .bind(id)
    .bind(workspace_id)
    .bind(workflow_id)
    .bind(&raw_file_ids)
    .bind(&table_names)
    .fetch_one(pool)
    .await
}

pub async fn fail_lake_import_job(
    pool: &PgPool,
    id: Uuid,
    error: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE lake_import_jobs SET status = 'FAILED', error_message = $2, completed_at = NOW() WHERE id = $1"
    )
    .bind(id)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_lake_import_job(
    pool: &PgPool,
    workspace_id: Uuid,
    job_id: Uuid,
) -> Result<Option<LakeImportJob>, sqlx::Error> {
    sqlx::query_as::<_, LakeImportJob>(
        "SELECT * FROM lake_import_jobs WHERE id = $1 AND workspace_id = $2"
    )
    .bind(job_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

pub async fn delete_lake_table(
    pool: &PgPool,
    workspace_id: Uuid,
    table_id: Uuid,
) -> Result<Result<(), String>, sqlx::Error> {
    let referenced: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM repository_dataset_tables dt JOIN repository_datasets d ON d.id = dt.dataset_id WHERE d.workspace_id = $1 AND dt.lake_table_id = $2)"
    )
    .bind(workspace_id)
    .bind(table_id)
    .fetch_one(pool)
    .await?;

    if referenced {
        return Ok(Err("Table cannot be deleted because it is part of a repository dataset".to_string()));
    }

    sqlx::query("DELETE FROM lake_tables WHERE id = $1")
        .bind(table_id)
        .execute(pool)
        .await?;

    Ok(Ok(()))
}

pub async fn create_repository_dataset(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    name: String,
    description: Option<String>,
    table_ids: Vec<Uuid>,
) -> Result<Result<RepositoryDataset, String>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let name_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM repository_datasets WHERE workspace_id = $1 AND name = $2)"
    )
    .bind(workspace_id)
    .bind(&name)
    .fetch_one(&mut *tx)
    .await?;

    if name_exists {
        return Ok(Err("Dataset name already exists in this workspace".to_string()));
    }

    let dataset = sqlx::query_as::<_, RepositoryDataset>(
        "INSERT INTO repository_datasets (id, workspace_id, name, description) VALUES ($1, $2, $3, $4) RETURNING *"
    )
    .bind(id)
    .bind(workspace_id)
    .bind(&name)
    .bind(description)
    .fetch_one(&mut *tx)
    .await?;

    for table_id in &table_ids {
        sqlx::query(
            "INSERT INTO repository_dataset_tables (dataset_id, lake_table_id) VALUES ($1, $2)"
        )
        .bind(id)
        .bind(table_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    let mut dataset_with_tables = dataset;
    dataset_with_tables.table_ids = table_ids;
    Ok(Ok(dataset_with_tables))
}

pub async fn update_repository_dataset(
    pool: &PgPool,
    workspace_id: Uuid,
    dataset_id: Uuid,
    name: String,
    description: Option<String>,
    table_ids: Vec<Uuid>,
) -> Result<Result<RepositoryDataset, String>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let name_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM repository_datasets WHERE workspace_id = $1 AND name = $2 AND id != $3)"
    )
    .bind(workspace_id)
    .bind(&name)
    .bind(dataset_id)
    .fetch_one(&mut *tx)
    .await?;

    if name_exists {
        return Ok(Err("Dataset name already exists in this workspace".to_string()));
    }

    let dataset = sqlx::query_as::<_, RepositoryDataset>(
        "UPDATE repository_datasets SET name = $3, description = $4 WHERE id = $1 AND workspace_id = $2 RETURNING *"
    )
    .bind(dataset_id)
    .bind(workspace_id)
    .bind(&name)
    .bind(description)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(mut dataset) = dataset else {
        return Ok(Err("Repository dataset not found".to_string()));
    };

    sqlx::query("DELETE FROM repository_dataset_tables WHERE dataset_id = $1")
        .bind(dataset_id)
        .execute(&mut *tx)
        .await?;

    for table_id in &table_ids {
        sqlx::query(
            "INSERT INTO repository_dataset_tables (dataset_id, lake_table_id) VALUES ($1, $2)"
        )
        .bind(dataset_id)
        .bind(table_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    dataset.table_ids = table_ids;
    Ok(Ok(dataset))
}

pub async fn delete_repository_dataset(
    pool: &PgPool,
    workspace_id: Uuid,
    dataset_id: Uuid,
) -> Result<Option<RepositoryDataset>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let table_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT lake_table_id FROM repository_dataset_tables WHERE dataset_id = $1"
    )
    .bind(dataset_id)
    .fetch_all(&mut *tx)
    .await?;

    let dataset = sqlx::query_as::<_, RepositoryDataset>(
        "DELETE FROM repository_datasets WHERE id = $1 AND workspace_id = $2 RETURNING *"
    )
    .bind(dataset_id)
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(mut dataset) = dataset else {
        return Ok(None);
    };

    tx.commit().await?;
    dataset.table_ids = table_ids;
    Ok(Some(dataset))
}

pub async fn get_dataset_reconciliation_job(
    pool: &PgPool,
    workspace_id: Uuid,
    job_id: Uuid,
) -> Result<Option<DatasetReconciliationJob>, sqlx::Error> {
    sqlx::query_as::<_, DatasetReconciliationJob>(
        "SELECT * FROM dataset_reconciliation_jobs WHERE id = $1 AND workspace_id = $2"
    )
    .bind(job_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

pub async fn find_raw_asset(
    pool: &PgPool,
    workspace_id: Uuid,
    asset_id: Uuid,
) -> Result<Option<RawAsset>, sqlx::Error> {
    sqlx::query_as::<_, RawAsset>(
        "SELECT * FROM raw_assets WHERE id = $1 AND workspace_id = $2"
    )
    .bind(asset_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

pub async fn find_lake_table(
    pool: &PgPool,
    workspace_id: Uuid,
    table_id: Uuid,
) -> Result<Option<LakeTable>, sqlx::Error> {
    sqlx::query_as::<_, LakeTable>(
        "SELECT * FROM lake_tables WHERE id = $1 AND workspace_id = $2"
    )
    .bind(table_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

pub fn validate_repository_dataset_name(name: &str) -> Result<String, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        Err("Repository dataset name is required".to_string())
    } else if name.len() > 255 {
        Err("Repository dataset name must be 255 characters or shorter".to_string())
    } else {
        Ok(name)
    }
}

pub async fn get_completed_query_execution_info(
    pool: &PgPool,
    workspace_id: Uuid,
    execution_id: Uuid,
) -> Result<Option<(String, String, String, Option<Uuid>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT sql_text,status,purpose,environment_id FROM query_executions WHERE id = $1 AND workspace_id = $2"
    )
    .bind(execution_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

pub async fn find_repository_dataset_with_tables(
    pool: &PgPool,
    workspace_id: Uuid,
    dataset_id: Uuid,
) -> Result<Option<RepositoryDataset>, sqlx::Error> {
    sqlx::query_as("SELECT d.id,d.workspace_id,d.name,d.description,COALESCE(array_agg(dt.lake_table_id) FILTER (WHERE dt.lake_table_id IS NOT NULL),ARRAY[]::uuid[]) table_ids,d.created_at FROM repository_datasets d LEFT JOIN repository_dataset_tables dt ON dt.dataset_id=d.id WHERE d.id=$1 AND d.workspace_id=$2 GROUP BY d.id")
        .bind(dataset_id)
        .bind(workspace_id)
        .fetch_optional(pool)
        .await
}

pub async fn lake_table_name_exists(
    pool: &PgPool,
    workspace_id: Uuid,
    name: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lake_tables WHERE workspace_id = $1 AND name = $2)")
        .bind(workspace_id)
        .bind(name)
        .fetch_one(pool)
        .await
}

pub async fn repository_dataset_name_exists(
    pool: &PgPool,
    workspace_id: Uuid,
    name: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM repository_datasets WHERE workspace_id = $1 AND name = $2)")
        .bind(workspace_id)
        .bind(name)
        .fetch_one(pool)
        .await
}

pub async fn create_lake_table_from_query_parquet(
    pool: &PgPool,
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
    let mut transaction = pool.begin().await?;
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

pub async fn verify_lake_tables_exist(
    pool: &PgPool,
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
    .fetch_one(pool)
    .await?;
    Ok(found == table_ids.len() as i64)
}

pub async fn create_reconciliation_job(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    dataset_id: Uuid,
    operation: &str,
    name: Option<String>,
    description: Option<String>,
    table_ids: Vec<Uuid>,
    workflow_id: String,
) -> Result<DatasetReconciliationJob, sqlx::Error> {
    sqlx::query_as::<_, DatasetReconciliationJob>(
        "INSERT INTO dataset_reconciliation_jobs(id,workspace_id,dataset_id,operation,requested_name,requested_description,requested_table_ids,workflow_id) VALUES($1,$2,$3,$4,$5,$6,$7,$8) RETURNING *"
    )
    .bind(id)
    .bind(workspace_id)
    .bind(dataset_id)
    .bind(operation)
    .bind(name)
    .bind(description)
    .bind(serde_json::to_value(table_ids).unwrap())
    .bind(workflow_id)
    .fetch_one(pool)
    .await
}

pub async fn fail_reconciliation_job(
    pool: &PgPool,
    id: Uuid,
    error: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE dataset_reconciliation_jobs SET status = 'FAILED', error_message = $2, completed_at = NOW() WHERE id = $1"
    )
    .bind(id)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn cleanup_query_table(
    pool: &PgPool,
    workspace_id: Uuid,
    asset_id: Uuid,
    table_name: &str,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query("DELETE FROM lake_tables WHERE workspace_id=$1 AND name=$2")
        .bind(workspace_id)
        .bind(table_name)
        .execute(pool)
        .await?;
    let _ = sqlx::query("DELETE FROM raw_assets WHERE id=$1")
        .bind(asset_id)
        .execute(pool)
        .await?;
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::{
        export_query_to_parquet, format_for, safe_name, validate_repository_dataset_name,
    };
    use std::path::Path;
    #[test]
    fn scopes_names_and_formats() {
        assert!(safe_name("../bad").is_err());
        assert_eq!(format_for(Path::new("rows.JSONL")), Some("JSONL"));
        assert_eq!(format_for(Path::new("rows.txt")), None);
    }

    #[test]
    fn validates_repository_dataset_name_inputs() {
        assert!(validate_repository_dataset_name("").is_err());
        assert!(validate_repository_dataset_name(&"a".repeat(256)).is_err());
        assert_eq!(
            validate_repository_dataset_name(" marketing_campaign ").unwrap(),
            "marketing_campaign"
        );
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
