use crate::modules::environments::ProviderType;
pub use crate::modules::lake::model::{
    normalized_table_name as normalized_lake_table_name, quoted_table_name as sql_name,
};
use crate::modules::lake::{ImportedLakeTable, LakeTableName};
use crate::modules::raw_assets::RawFile;
use crate::shared::schema::RelationColumn;
use crate::shared::storage::{
    local_raw::{raw_dir, ROOT},
    object_storage,
};
use duckdb::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LakeTable {
    name: LakeTableName,
}

impl LakeTable {
    pub fn new(name: LakeTableName) -> Self {
        Self { name }
    }

    pub fn name(&self) -> &LakeTableName {
        &self.name
    }

    pub fn sql_name(&self) -> Result<String, String> {
        sql_name(self.name.as_str())
    }

    pub fn escaped_name(&self) -> String {
        self.name.as_str().replace('"', "\"\"")
    }

    pub fn exists(&self, connection: &Connection) -> Result<bool, String> {
        connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM duckdb_tables() WHERE database_name='lake' AND schema_name='main' AND table_name=?)",
                [self.name.as_str()],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())
    }

    pub fn drop(&self, connection: &Connection) -> Result<(), String> {
        connection
            .execute_batch(&format!(
                "DROP TABLE IF EXISTS lake.main.\"{}\";",
                self.escaped_name()
            ))
            .map_err(|e| e.to_string())
    }

    pub fn details(
        &self,
        connection: &Connection,
        source: Option<String>,
    ) -> Result<ImportedLakeTable, String> {
        let name_quoted = self.sql_name()?;
        let count = connection
            .query_row(
                &format!("SELECT COUNT(*) FROM lake.main.{name_quoted}"),
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let mut statement = connection
            .prepare(&format!("DESCRIBE lake.main.{name_quoted}"))
            .map_err(|e| e.to_string())?;
        let columns = statement
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let columns = columns
            .into_iter()
            .map(|(name, data_type)| RelationColumn::new(name, data_type))
            .collect::<Result<Vec<_>, _>>()?;
        ImportedLakeTable::new(self.name.clone(), count, columns, source)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LakeCatalog {
    workspace_id: Uuid,
}

impl LakeCatalog {
    pub fn new(workspace_id: Uuid) -> Self {
        Self { workspace_id }
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn catalog_path(&self) -> PathBuf {
        PathBuf::from(ROOT)
            .join("lake")
            .join(self.workspace_id.to_string())
            .join("catalog.duckdb")
    }

    pub fn data_path(&self) -> PathBuf {
        PathBuf::from(ROOT)
            .join("lake")
            .join(self.workspace_id.to_string())
            .join("data")
    }

    pub fn table(&self, table_name: &LakeTableName) -> LakeTable {
        LakeTable::new(table_name.clone())
    }

    pub fn table_exists(
        &self,
        connection: &Connection,
        table_name: &LakeTableName,
    ) -> Result<bool, String> {
        self.table(table_name).exists(connection)
    }

    pub fn attach(&self, connection: &Connection) -> Result<(), String> {
        let catalog = self.catalog_path();
        let remote_storage = object_storage::configure_duckdb(connection)?;
        let data = remote_storage
            .as_ref()
            .map(|config| config.data_url(self.workspace_id))
            .unwrap_or_else(|| self.data_path().display().to_string());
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

    pub fn drop_table(&self, name: &LakeTableName) -> Result<(), String> {
        let connection = Connection::open_in_memory().map_err(|e| e.to_string())?;
        self.attach(&connection)?;
        self.table(name).drop(&connection)
    }

    pub fn import_file(
        &self,
        file: &RawFile,
        requested_name: &LakeTableName,
    ) -> Result<Vec<ImportedLakeTable>, String> {
        let path = raw_dir(file.asset_id)
            .join("files")
            .join(&file.original_file_name);
        let connection = Connection::open_in_memory().map_err(|e| e.to_string())?;
        self.attach(&connection)?;
        match file.format() {
            Some(crate::modules::raw_assets::RawAssetFormat::Csv) => {
                self.import_duckdb_file(&connection, &path, requested_name, "read_csv_auto")
            }
            Some(crate::modules::raw_assets::RawAssetFormat::Jsonl) => {
                self.import_duckdb_file(&connection, &path, requested_name, "read_json_auto")
            }
            Some(crate::modules::raw_assets::RawAssetFormat::Parquet) => {
                self.import_duckdb_file(&connection, &path, requested_name, "read_parquet")
            }
            Some(crate::modules::raw_assets::RawAssetFormat::Sqlite) => {
                self.import_sqlite(&connection, &path, requested_name)
            }
            _ => Err("Unsupported raw file format".to_string()),
        }
    }

    fn import_duckdb_file(
        &self,
        connection: &Connection,
        path: &Path,
        name: &LakeTableName,
        function: &str,
    ) -> Result<Vec<ImportedLakeTable>, String> {
        let table = self.table(name);
        let table_name_quoted = table.sql_name()?;
        connection
            .execute_batch(&format!(
                "CREATE TABLE IF NOT EXISTS lake.main.{table_name_quoted} AS SELECT * FROM {function}({});",
                quote(&path.display().to_string())
            ))
            .map_err(|e| e.to_string())?;
        table.details(connection, None).map(|detail| vec![detail])
    }

    fn import_sqlite(
        &self,
        connection: &Connection,
        path: &Path,
        name: &LakeTableName,
    ) -> Result<Vec<ImportedLakeTable>, String> {
        let source =
            rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|e| e.to_string())?;
        let names = source
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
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
            let target_name = if name.as_str().is_empty() {
                LakeTableName::new(&source_name)?
            } else {
                LakeTableName::new(&format!("{}_{}", name.as_str(), source_name))?
            };
            let target_table = self.table(&target_name);
            let target_name_quoted = target_table.sql_name()?;
            let source_name_quoted = format!("\"{}\"", source_name.replace('"', "\"\""));
            connection
                .execute_batch(&format!(
                    "CREATE TABLE IF NOT EXISTS lake.main.{target_name_quoted} AS SELECT * FROM source.{source_name_quoted};"
                ))
                .map_err(|e| e.to_string())?;
            imported.push(target_table.details(connection, Some(source_name))?);
        }
        connection
            .execute_batch("DETACH source;")
            .map_err(|e| e.to_string())?;
        Ok(imported)
    }

    pub fn promote_dbt_relation(
        &self,
        database_path: &Path,
        relation_name: &str,
        lake_table_name: &LakeTableName,
        run_id: Uuid,
    ) -> Result<crate::modules::lake::catalog::LakePromotionReceipt, String> {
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
        self.attach(&lake)?;
        let table = self.table(lake_table_name);
        let name = table.sql_name()?;
        let backup_name = format!(
            "__dbt_backup_{}_{}",
            lake_table_name.as_str(),
            run_id.simple()
        );
        let backup = sql_name(&backup_name)?;
        let has_existing = table.exists(&lake)?;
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
        let details = table.details(&lake, Some(relation_name.to_string()))?;
        let _ = std::fs::remove_file(temporary_parquet);
        Ok(crate::modules::lake::catalog::LakePromotionReceipt::new(
            details,
            has_existing.then_some(backup_name),
        ))
    }

    pub fn finalize_dbt_promotion(&self, backup_table_name: Option<&str>) -> Result<(), String> {
        let Some(backup_table_name) = backup_table_name else {
            return Ok(());
        };
        let lake = Connection::open_in_memory().map_err(|error| error.to_string())?;
        self.attach(&lake)?;
        self.table(&LakeTableName::new(backup_table_name)?)
            .drop(&lake)
    }

    pub fn rollback_dbt_promotion(
        &self,
        lake_table_name: &LakeTableName,
        backup_table_name: Option<&str>,
    ) -> Result<(), String> {
        let lake = Connection::open_in_memory().map_err(|error| error.to_string())?;
        self.attach(&lake)?;
        let table = self.table(lake_table_name);
        let table_sql = table.sql_name()?;
        let Some(backup_table_name) = backup_table_name else {
            return table.drop(&lake);
        };
        let backup = sql_name(backup_table_name)?;
        lake.execute_batch(&format!(
            "DROP TABLE IF EXISTS lake.main.{table_sql}; ALTER TABLE lake.main.{backup} RENAME TO {table_sql};"
        ))
        .map_err(|error| error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentDatabase {
    environment_id: Uuid,
    provider: ProviderType,
}

impl EnvironmentDatabase {
    pub fn new(environment_id: Uuid, provider: ProviderType) -> Self {
        Self {
            environment_id,
            provider,
        }
    }

    pub fn from_provider_str(environment_id: Uuid, provider: &str) -> Result<Self, String> {
        let provider = provider.parse::<ProviderType>()?;
        Ok(Self::new(environment_id, provider))
    }

    pub fn environment_id(&self) -> Uuid {
        self.environment_id
    }

    pub fn provider(&self) -> ProviderType {
        self.provider
    }

    pub fn db_path(&self) -> PathBuf {
        let extension = match self.provider {
            ProviderType::DuckDb => "duckdb",
            ProviderType::Sqlite => "sqlite",
        };
        PathBuf::from(ROOT)
            .join("environments")
            .join(format!("{}.{}", self.environment_id, extension))
    }

    pub fn export_path_query_to_parquet(
        provider: ProviderType,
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
            ProviderType::DuckDb => connection
                .execute_batch(&format!(
                    "ATTACH {} AS selected_environment (READ_ONLY);",
                    quote(&db_path.display().to_string())
                ))
                .map_err(|e| e.to_string())?,
            ProviderType::Sqlite => {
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

    pub fn export_query_to_parquet(&self, sql: &str, parquet_path: &Path) -> Result<(), String> {
        Self::export_path_query_to_parquet(self.provider, &self.db_path(), sql, parquet_path)
    }
}

#[cfg(test)]
mod tests {
    use super::{EnvironmentDatabase, LakeCatalog, ProviderType};
    use duckdb::Connection;

    #[test]
    fn dbt_promotion_uses_duckdb_catalog_for_attached_lake_tables() {
        let connection = Connection::open_in_memory().unwrap();
        let catalog = LakeCatalog::new(uuid::Uuid::new_v4());
        let table =
            catalog.table(&crate::modules::lake::LakeTableName::new("nonexistent").unwrap());
        // duckdb_tables exists in duckdb
        let exists = table.exists(&connection);
        assert!(exists.is_ok());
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
        EnvironmentDatabase::export_path_query_to_parquet(
            ProviderType::DuckDb,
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
        EnvironmentDatabase::export_path_query_to_parquet(
            ProviderType::Sqlite,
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
