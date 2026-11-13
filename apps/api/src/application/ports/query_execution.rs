//! Query execution application port and repository boundaries (re-export).

pub use crate::modules::query_execution::model::{
    validate_sql, ExecutionStatus, QueryEngineError, QueryExecution, QueryExecutionTask,
    QueryOutput, QueryPurpose,
};
#[cfg(test)]
pub use crate::modules::query_execution::repository::{
    MockQueryEngineExecutor, MockQueryExecutionRepository,
};
pub use crate::modules::query_execution::repository::{
    QueryEngineExecutor, QueryExecutionRepository, QueryWorkflowLauncher,
};

// Transitional type aliases for backwards compatibility
pub type QueryExecutionRecord = QueryExecution;
pub type QueryExecutionTaskRecord = QueryExecutionTask;
