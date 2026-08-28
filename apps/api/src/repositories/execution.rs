//! Compatibility re-exports for query execution during DDD migration.

pub use crate::application::ports::query_execution::{
    QueryExecutionRecord, QueryExecutionRepository,
};
pub use crate::infrastructure::postgres::query_execution::PostgresQueryExecutionRepository;
pub type QueryExecution = QueryExecutionRecord;
