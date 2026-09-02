//! Query execution application port and repository boundaries.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use crate::domain::query_execution::{
    validate_sql, ExecutionStatus, QueryExecution, QueryPurpose, QueryExecutionTask,
};

// Transitional type aliases for backwards compatibility
pub type QueryExecutionRecord = QueryExecution;
pub type QueryExecutionTaskRecord = QueryExecutionTask;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryOutput {
    pub columns: Vec<String>,
    pub rows: Vec<serde_json::Value>,
    pub execution_time_ms: f64,
    pub row_count: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueryEngineError {
    pub message: String,
    pub execution_time_ms: f64,
}

impl QueryEngineError {
    pub fn new(message: impl Into<String>, execution_time_ms: f64) -> Self {
        Self {
            message: message.into(),
            execution_time_ms,
        }
    }
}

impl std::fmt::Display for QueryEngineError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait QueryExecutionRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, String>;
    async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String>;
    async fn result(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, String>;
    async fn cancel(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String>;
    async fn submit(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecution, String>;
    async fn find_task(
        &self,
        execution_id: Uuid,
    ) -> Result<Option<QueryExecutionTask>, String>;
    async fn get_result_value(
        &self,
        execution_id: Uuid,
    ) -> Result<Option<serde_json::Value>, String>;
    async fn start_execution(&self, execution_id: Uuid) -> Result<(), String>;
    async fn complete_execution(
        &self,
        execution_id: Uuid,
        status: &str,
        result: Option<serde_json::Value>,
        error_message: Option<&str>,
    ) -> Result<(), String>;
    async fn cancel_execution(&self, execution_id: Uuid) -> Result<(), String>;
    async fn fail_execution(&self, execution_id: Uuid, error_message: &str) -> Result<(), String>;
    async fn prune_historical(&self, workspace_id: Uuid) -> Result<(), String>;
}

#[async_trait::async_trait]
pub trait QueryWorkflowLauncher: Send + Sync {
    async fn start_query_execution(
        &self,
        execution_id: Uuid,
        workspace_id: Uuid,
        environment_provider: String,
        environment_db_path: String,
        sql_text: String,
        purpose: String,
    ) -> Result<(), String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait QueryEngineExecutor: Send + Sync {
    async fn execute_query(
        &self,
        provider: &str,
        db_path: &str,
        sql: &str,
        cancellation: Option<Box<dyn crate::application::ports::task::TaskCancellation>>,
    ) -> Result<QueryOutput, QueryEngineError>;
}

#[cfg(test)]
mod tests {
    use super::{QueryEngineExecutor, QueryExecutionRepository, QueryWorkflowLauncher};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_repo(_: Option<&dyn QueryExecutionRepository>) {}
        fn accepts_launcher(_: Option<&dyn QueryWorkflowLauncher>) {}
        fn accepts_executor(_: Option<&dyn QueryEngineExecutor>) {}
        accepts_repo(None);
        accepts_launcher(None);
        accepts_executor(None);
    }
}
