use std::fs;
use std::path::{PathBuf};
use sqlx::PgPool;
use uuid::Uuid;
use duckdb::Connection;

use super::raw::ROOT;
use super::lake::{environment_db_path, attach_lake, sql_name, quote};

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

// Queries (Read Side)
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
