mod duckdb;
use crate::schema::RelationSchema;
pub use duckdb::{DuckDbDriver, OfflineDuckDbDriver};
use std::sync::Arc;

pub const MAX_RESULT_ROWS: usize = 1_000;

pub enum EngineInterrupt {
    DuckDb(Arc<::duckdb::InterruptHandle>),
}

impl EngineInterrupt {
    pub fn interrupt(&self) {
        match self {
            Self::DuckDb(handle) => handle.interrupt(),
        }
    }
}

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

pub type QueryRows = (Vec<String>, Vec<serde_json::Value>, bool);

pub fn quote_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

pub fn require_database_file(db_path: &str) -> Result<(), String> {
    if std::path::Path::new(db_path).is_file() {
        Ok(())
    } else {
        Err(format!("Environment database file not found: {db_path}"))
    }
}
pub mod local_changes;
pub mod local_dbt;

pub mod extensions;
pub mod local_lake;
pub mod local_materialization;
