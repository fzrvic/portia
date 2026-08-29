use crate::domain::environments::ProviderType;
use duckdb::Connection;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use super::lake::{quote, sql_name, EnvironmentDatabase, LakeCatalog};
use crate::infrastructure::storage::raw::ROOT;

pub trait EnvironmentReconcilerDriver: Send + Sync {
    fn provision_empty(&self, db_path: &Path) -> Result<(), String>;
    fn attach_target(&self, connection: &Connection, target_path: &Path) -> Result<(), String>;
    fn clean_targeted_datasets(
        &self,
        connection: &Connection,
        memberships: &[(String, String)],
    ) -> Result<(), String>;
    fn reconcile_memberships(
        &self,
        connection: &Connection,
        memberships: &[(String, String)],
    ) -> Result<(), String>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct DuckDbReconcilerDriver;

impl DuckDbReconcilerDriver {
    pub fn new() -> Self {
        Self
    }
}

impl EnvironmentReconcilerDriver for DuckDbReconcilerDriver {
    fn provision_empty(&self, db_path: &Path) -> Result<(), String> {
        Connection::open(db_path).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn attach_target(&self, connection: &Connection, target_path: &Path) -> Result<(), String> {
        connection
            .execute_batch(&format!(
                "ATTACH {} AS target;",
                quote(&target_path.display().to_string())
            ))
            .map_err(|e| e.to_string())
    }

    fn clean_targeted_datasets(
        &self,
        connection: &Connection,
        memberships: &[(String, String)],
    ) -> Result<(), String> {
        let datasets: BTreeSet<_> = memberships.iter().map(|(dataset, _)| dataset).collect();
        for dataset in datasets {
            let dataset_sql = sql_name(dataset)?;
            connection
                .execute_batch(&format!(
                    "DROP SCHEMA IF EXISTS target.{dataset_sql} CASCADE;"
                ))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn reconcile_memberships(
        &self,
        connection: &Connection,
        memberships: &[(String, String)],
    ) -> Result<(), String> {
        for (dataset, table) in memberships {
            let dataset_sql = sql_name(dataset)?;
            let table_sql = sql_name(table)?;
            let ddl = format!(
                "CREATE SCHEMA IF NOT EXISTS target.{dataset_sql}; CREATE TABLE target.{dataset_sql}.{table_sql} AS SELECT * FROM lake.main.{table_sql};"
            );
            connection.execute_batch(&ddl).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SqliteReconcilerDriver;

impl SqliteReconcilerDriver {
    pub fn new() -> Self {
        Self
    }
}

impl EnvironmentReconcilerDriver for SqliteReconcilerDriver {
    fn provision_empty(&self, db_path: &Path) -> Result<(), String> {
        rusqlite::Connection::open(db_path).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn attach_target(&self, connection: &Connection, target_path: &Path) -> Result<(), String> {
        connection
            .execute_batch("LOAD sqlite;")
            .map_err(|e| format!("SQLite extension is unavailable: {e}"))?;
        connection
            .execute_batch(&format!(
                "ATTACH {} AS target (TYPE SQLITE);",
                quote(&target_path.display().to_string())
            ))
            .map_err(|e| e.to_string())
    }

    fn clean_targeted_datasets(
        &self,
        connection: &Connection,
        memberships: &[(String, String)],
    ) -> Result<(), String> {
        for (dataset, table) in memberships {
            let flat = sql_name(&format!(
                "{}__{}",
                dataset.trim_matches('"'),
                table.trim_matches('"')
            ))?;
            connection
                .execute_batch(&format!("DROP TABLE IF EXISTS target.main.{flat};"))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn reconcile_memberships(
        &self,
        connection: &Connection,
        memberships: &[(String, String)],
    ) -> Result<(), String> {
        for (dataset, table) in memberships {
            let flat = sql_name(&format!(
                "{}__{}",
                dataset.trim_matches('"'),
                table.trim_matches('"')
            ))?;
            let table_sql = sql_name(table)?;
            let ddl =
                format!("CREATE TABLE target.main.{flat} AS SELECT * FROM lake.main.{table_sql};");
            connection.execute_batch(&ddl).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

static DUCKDB_RECONCILER_DRIVER: DuckDbReconcilerDriver = DuckDbReconcilerDriver;
static SQLITE_RECONCILER_DRIVER: SqliteReconcilerDriver = SqliteReconcilerDriver;

pub fn reconciler_driver_for(provider: ProviderType) -> &'static dyn EnvironmentReconcilerDriver {
    match provider {
        ProviderType::DuckDb => &DUCKDB_RECONCILER_DRIVER,
        ProviderType::Sqlite => &SQLITE_RECONCILER_DRIVER,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentReconciler {
    workspace_id: Uuid,
    environment_id: Uuid,
    provider: ProviderType,
}

impl EnvironmentReconciler {
    pub fn new(workspace_id: Uuid, environment_id: Uuid, provider: ProviderType) -> Self {
        Self {
            workspace_id,
            environment_id,
            provider,
        }
    }

    pub fn build_reconciled_database(
        &self,
        memberships: &[(String, String)],
        preserve_unaffected_datasets: bool,
    ) -> Result<PathBuf, String> {
        let env_db = EnvironmentDatabase::new(self.environment_id, self.provider);
        let target_path = env_db.db_path();
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let temporary = target_path.with_extension(format!("{}.staged", uuid::Uuid::new_v4()));
        let is_targeted_refresh = preserve_unaffected_datasets && target_path.exists();
        if is_targeted_refresh {
            fs::copy(&target_path, &temporary).map_err(|e| e.to_string())?;
        }

        let connection = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let catalog = LakeCatalog::new(self.workspace_id);
        catalog.attach(&connection)?;

        let driver = reconciler_driver_for(self.provider);
        driver.attach_target(&connection, &temporary)?;

        if is_targeted_refresh {
            driver.clean_targeted_datasets(&connection, memberships)?;
        }

        driver.reconcile_memberships(&connection, memberships)?;

        drop(connection);
        Ok(temporary)
    }
}

pub fn provision_empty_environment(environment_id: Uuid, provider: &str) -> Result<String, String> {
    let provider = provider.parse::<ProviderType>()?;
    let env_db = EnvironmentDatabase::new(environment_id, provider);
    let path = env_db.db_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if !path.exists() {
        let driver = reconciler_driver_for(provider);
        driver.provision_empty(&path)?;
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
    let provider = provider.parse::<ProviderType>()?;
    let reconciler = EnvironmentReconciler::new(workspace_id, environment_id, provider);
    reconciler.build_reconciled_database(memberships, preserve_unaffected_datasets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provisions_empty_databases_for_both_engines() {
        let directory =
            std::env::temp_dir().join(format!("learnsql-recon-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let duck_path = directory.join("empty.duckdb");
        let sqlite_path = directory.join("empty.sqlite");

        let duck_driver = reconciler_driver_for(ProviderType::DuckDb);
        let sqlite_driver = reconciler_driver_for(ProviderType::Sqlite);

        duck_driver.provision_empty(&duck_path).unwrap();
        sqlite_driver.provision_empty(&sqlite_path).unwrap();

        assert!(duck_path.is_file());
        assert!(sqlite_path.is_file());

        fs::remove_dir_all(directory).unwrap();
    }
}
