use duckdb::Connection;
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

use super::lake::{quote, sql_name, EnvironmentDatabase, LakeCatalog};
use crate::infrastructure::storage::raw::ROOT;

pub fn provision_empty_environment(environment_id: Uuid, provider: &str) -> Result<String, String> {
    let env_db = EnvironmentDatabase::from_provider_str(environment_id, provider)?;
    let path = env_db.db_path();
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
    preserve_unaffected_datasets: bool,
) -> Result<PathBuf, String> {
    let env_db = EnvironmentDatabase::from_provider_str(environment_id, provider)?;
    let target_path = env_db.db_path();
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temporary = target_path.with_extension(format!("{}.staged", uuid::Uuid::new_v4()));
    let is_targeted_refresh = preserve_unaffected_datasets && target_path.exists();
    if is_targeted_refresh {
        // Start from the last consistent environment database, then replace
        // only the dataset relations selected by the Lake-change scope.
        fs::copy(&target_path, &temporary).map_err(|e| e.to_string())?;
    }
    let connection = Connection::open_in_memory().map_err(|e| e.to_string())?;
    let catalog = LakeCatalog::new(workspace_id);
    catalog.attach(&connection)?;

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
    if is_targeted_refresh {
        match provider {
            "DUCKDB" => {
                let datasets: std::collections::BTreeSet<_> =
                    memberships.iter().map(|(dataset, _)| dataset).collect();
                for dataset in datasets {
                    let dataset = sql_name(dataset)?;
                    connection
                        .execute_batch(&format!("DROP SCHEMA IF EXISTS target.{dataset} CASCADE;"))
                        .map_err(|e| e.to_string())?;
                }
            }
            "SQLITE" => {
                for (dataset, table) in memberships {
                    let dataset = sql_name(dataset)?;
                    let table = sql_name(table)?;
                    let flat = sql_name(&format!(
                        "{}__{}",
                        dataset.trim_matches('"'),
                        table.trim_matches('"')
                    ))?;
                    connection
                        .execute_batch(&format!("DROP TABLE IF EXISTS target.main.{flat};"))
                        .map_err(|e| e.to_string())?;
                }
            }
            _ => unreachable!(),
        }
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
