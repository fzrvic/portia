use std::{
    fs,
    path::{Path, PathBuf},
};

use duckdb::Connection;
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::{LakeTable, RawAsset, RawFile, RepositoryDataset};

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

#[cfg(test)]
mod tests {
    use super::{export_query_to_parquet, format_for, safe_name};
    use std::path::Path;
    #[test]
    fn scopes_names_and_formats() {
        assert!(safe_name("../bad").is_err());
        assert_eq!(format_for(Path::new("rows.JSONL")), Some("JSONL"));
        assert_eq!(format_for(Path::new("rows.txt")), None);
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
