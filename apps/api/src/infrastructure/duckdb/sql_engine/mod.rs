mod duckdb;
mod sqlite;

pub use self::duckdb::DuckDbDriver;
pub use self::sqlite::SqliteDriver;

use crate::domain::data_schema::RelationSchema;
use std::{sync::Arc, time::Instant};

pub const MAX_RESULT_ROWS: usize = 1_000;

pub enum EngineInterrupt {
    DuckDb(Arc<::duckdb::InterruptHandle>),
    Sqlite(rusqlite::InterruptHandle),
}

impl EngineInterrupt {
    pub fn interrupt(&self) {
        match self {
            Self::DuckDb(handle) => handle.interrupt(),
            Self::Sqlite(handle) => handle.interrupt(),
        }
    }
}

use crate::domain::environments::ProviderType;

pub trait SqlEngineDriver: Send + Sync {
    fn inspect_schema(&self, db_path: &str) -> Result<Vec<RelationSchema>, String>;
    fn execute_query(
        &self,
        db_path: &str,
        sql: &str,
        register_interrupt: Box<dyn FnOnce(EngineInterrupt) + Send>,
    ) -> Result<QueryRows, String>;
}

impl<T: ?Sized + SqlEngineDriver> SqlEngineDriver for &T {
    fn inspect_schema(&self, db_path: &str) -> Result<Vec<RelationSchema>, String> {
        (**self).inspect_schema(db_path)
    }
    fn execute_query(
        &self,
        db_path: &str,
        sql: &str,
        register_interrupt: Box<dyn FnOnce(EngineInterrupt) + Send>,
    ) -> Result<QueryRows, String> {
        (**self).execute_query(db_path, sql, register_interrupt)
    }
}

impl<T: ?Sized + SqlEngineDriver> SqlEngineDriver for Arc<T> {
    fn inspect_schema(&self, db_path: &str) -> Result<Vec<RelationSchema>, String> {
        (**self).inspect_schema(db_path)
    }
    fn execute_query(
        &self,
        db_path: &str,
        sql: &str,
        register_interrupt: Box<dyn FnOnce(EngineInterrupt) + Send>,
    ) -> Result<QueryRows, String> {
        (**self).execute_query(db_path, sql, register_interrupt)
    }
}

static DUCKDB_DRIVER: DuckDbDriver = DuckDbDriver;
static SQLITE_DRIVER: SqliteDriver = SqliteDriver;

pub fn driver_for(provider: ProviderType) -> &'static dyn SqlEngineDriver {
    match provider {
        ProviderType::DuckDb => &DUCKDB_DRIVER,
        ProviderType::Sqlite => &SQLITE_DRIVER,
    }
}

#[derive(Debug, Clone)]
pub struct SqlEngine<D: SqlEngineDriver = &'static dyn SqlEngineDriver> {
    driver: D,
}

impl<D: SqlEngineDriver> SqlEngine<D> {
    pub fn new(driver: D) -> Self {
        Self { driver }
    }

    pub fn driver(&self) -> &D {
        &self.driver
    }

    pub async fn inspect_schema(&self, db_path: String) -> Result<Vec<RelationSchema>, String>
    where
        D: Clone + 'static,
    {
        let driver = self.driver.clone();
        tokio::task::spawn_blocking(move || driver.inspect_schema(&db_path))
            .await
            .map_err(|error| error.to_string())?
    }

    pub async fn execute_query<F>(
        &self,
        db_path: String,
        sql: String,
        register_interrupt: F,
    ) -> Result<
        crate::application::ports::query_execution::QueryOutput,
        crate::application::ports::query_execution::QueryEngineError,
    >
    where
        D: Clone + 'static,
        F: FnOnce(EngineInterrupt) + Send + 'static,
    {
        let started = Instant::now();
        let driver = self.driver.clone();
        let result = tokio::task::spawn_blocking(move || {
            driver.execute_query(&db_path, &sql, Box::new(register_interrupt))
        })
        .await
        .map_err(|error| error.to_string())
        .and_then(|result| result);

        let execution_time_ms = (started.elapsed().as_secs_f64() * 100_000.0).round() / 100.0;

        match result {
            Ok((columns, rows, truncated)) => {
                Ok(crate::application::ports::query_execution::QueryOutput {
                    row_count: rows.len(),
                    columns,
                    rows,
                    execution_time_ms,
                    truncated,
                })
            }
            Err(error) => Err(
                crate::application::ports::query_execution::QueryEngineError::new(
                    error,
                    execution_time_ms,
                ),
            ),
        }
    }
}

impl SqlEngine<&'static dyn SqlEngineDriver> {
    pub fn for_provider(provider: ProviderType) -> Self {
        Self::new(driver_for(provider))
    }

    pub fn from_provider_str(provider: &str) -> Result<Self, String> {
        let provider = provider.parse::<ProviderType>()?;
        Ok(Self::for_provider(provider))
    }
}

impl SqlEngine<DuckDbDriver> {
    pub fn duckdb() -> Self {
        Self::new(DuckDbDriver::new())
    }
}

impl SqlEngine<SqliteDriver> {
    pub fn sqlite() -> Self {
        Self::new(SqliteDriver::new())
    }
}

pub(super) type QueryRows = (Vec<String>, Vec<serde_json::Value>, bool);

pub(super) fn quote_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

pub(super) fn require_database_file(db_path: &str) -> Result<(), String> {
    if std::path::Path::new(db_path).is_file() {
        Ok(())
    } else {
        Err(format!("Environment database file not found: {db_path}"))
    }
}

#[derive(Default, Clone)]
pub struct DuckDbEnvironmentSchemaInspector;

impl DuckDbEnvironmentSchemaInspector {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait::async_trait]
impl crate::application::ports::environment::EnvironmentSchemaInspector
    for DuckDbEnvironmentSchemaInspector
{
    async fn inspect_schema(
        &self,
        provider_type: ProviderType,
        db_path: String,
    ) -> Result<Vec<crate::application::ports::environment::TableSchemaRecord>, String> {
        let engine = SqlEngine::for_provider(provider_type);
        let tables = engine.inspect_schema(db_path).await?;
        Ok(tables
            .into_iter()
            .map(
                |t| crate::application::ports::environment::TableSchemaRecord {
                    name: t.name,
                    columns: t.columns,
                },
            )
            .collect())
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct DuckDbSqlEngine;

impl DuckDbSqlEngine {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait::async_trait]
impl crate::application::ports::query_execution::QueryEngineExecutor for DuckDbSqlEngine {
    async fn execute_query(
        &self,
        provider: &str,
        db_path: &str,
        sql: &str,
        cancellation: Option<
            Box<dyn crate::application::ports::query_execution::QueryCancellation>,
        >,
    ) -> Result<
        crate::application::ports::query_execution::QueryOutput,
        crate::application::ports::query_execution::QueryEngineError,
    > {
        let interrupt = Arc::new(std::sync::Mutex::new(None::<EngineInterrupt>));
        let cancel_interrupt = interrupt.clone();
        let cancel_task = cancellation.map(|signal| {
            tokio::spawn(async move {
                signal.cancelled().await;
                if let Ok(guard) = cancel_interrupt.lock() {
                    if let Some(handle) = guard.as_ref() {
                        handle.interrupt();
                    }
                }
            })
        });

        let register_interrupt = move |handle| {
            if let Ok(mut slot) = interrupt.lock() {
                *slot = Some(handle);
            }
        };

        let result = match SqlEngine::from_provider_str(provider) {
            Ok(engine) => {
                engine
                    .execute_query(db_path.to_string(), sql.to_string(), register_interrupt)
                    .await
            }
            Err(err) => {
                Err(crate::application::ports::query_execution::QueryEngineError::new(err, 0.0))
            }
        };

        if let Some(task) = cancel_task {
            task.abort();
        }

        result
    }
}

#[cfg(test)]

mod tests {
    use super::{
        driver_for, DuckDbDriver, EngineInterrupt, ProviderType, QueryRows, SqlEngine,
        SqlEngineDriver, SqliteDriver, MAX_RESULT_ROWS,
    };
    use crate::domain::data_schema::RelationSchema;

    #[derive(Clone)]
    struct MockSqlDriver {
        schema_table: String,
        query_col: String,
    }

    impl SqlEngineDriver for MockSqlDriver {
        fn inspect_schema(&self, _db_path: &str) -> Result<Vec<RelationSchema>, String> {
            Ok(vec![RelationSchema {
                name: self.schema_table.clone(),
                row_count: 42,
                columns: vec![],
            }])
        }

        fn execute_query(
            &self,
            _db_path: &str,
            _sql: &str,
            _register_interrupt: Box<dyn FnOnce(EngineInterrupt) + Send>,
        ) -> Result<QueryRows, String> {
            Ok((
                vec![self.query_col.clone()],
                vec![serde_json::json!({&self.query_col: 100})],
                false,
            ))
        }
    }

    #[tokio::test]
    async fn sql_engine_supports_injected_custom_driver() {
        let mock_driver = MockSqlDriver {
            schema_table: "mock_table".to_string(),
            query_col: "mock_col".to_string(),
        };
        let engine = SqlEngine::new(mock_driver);

        let schema = engine
            .inspect_schema("ignored.db".to_string())
            .await
            .unwrap();
        assert_eq!(schema.len(), 1);
        assert_eq!(schema[0].name, "mock_table");

        let result = engine
            .execute_query("ignored.db".to_string(), "SELECT 1".to_string(), |_| {})
            .await
            .unwrap();
        assert_eq!(result.columns, vec!["mock_col"]);
        assert_eq!(result.row_count, 1);
        assert_eq!(result.rows[0]["mock_col"], 100);
    }

    #[test]
    fn queries_both_engines_read_only_with_capped_results() {
        let directory =
            std::env::temp_dir().join(format!("learnsql-engine-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let sqlite_path = directory.join("test.sqlite");
        let sqlite = rusqlite::Connection::open(&sqlite_path).unwrap();
        sqlite
            .execute_batch("CREATE TABLE items AS SELECT 1 AS id, 'one' AS name;")
            .unwrap();
        drop(sqlite);
        let duckdb_path = directory.join("test.duckdb");
        let duckdb = ::duckdb::Connection::open(&duckdb_path).unwrap();
        duckdb
            .execute_batch("CREATE TABLE items AS SELECT range AS id FROM range(0, 1002);")
            .unwrap();
        drop(duckdb);

        // Verify polymorphic driver dispatch via trait
        for (provider, path, expected_table_name) in [
            (ProviderType::Sqlite, &sqlite_path, "items"),
            (ProviderType::DuckDb, &duckdb_path, "main.items"),
        ] {
            let path = path.to_string_lossy();
            let driver = driver_for(provider);
            assert_eq!(
                driver.inspect_schema(&path).unwrap()[0].name,
                expected_table_name
            );
            assert!(driver
                .execute_query(&path, "CREATE TABLE blocked (id INTEGER)", Box::new(|_| {}))
                .is_err());
        }

        // Test concrete struct instances directly
        let duckdb_driver = DuckDbDriver::new();
        let sqlite_driver = SqliteDriver::new();

        let (_, rows, truncated) = duckdb_driver
            .execute_query(
                &duckdb_path.to_string_lossy(),
                "SELECT * FROM items",
                Box::new(|_| {}),
            )
            .unwrap();
        assert_eq!(rows.len(), MAX_RESULT_ROWS);
        assert!(truncated);

        assert!(duckdb_driver
            .execute_query(
                &directory.join("missing.duckdb").to_string_lossy(),
                "SELECT 1",
                Box::new(|_| {}),
            )
            .is_err());
        assert!(sqlite_driver
            .execute_query(
                &directory.join("missing.sqlite").to_string_lossy(),
                "SELECT 1",
                Box::new(|_| {}),
            )
            .is_err());
        assert!("POSTGRES".parse::<ProviderType>().is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
