//! Query execution application port.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryExecutionRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Option<Uuid>,
    pub query_engine_id: Option<Uuid>,
    pub sql_text: String,
    pub purpose: String, // 'EDITOR', 'PREVIEW'
    pub status: String,  // 'QUEUED', 'RUNNING', 'COMPLETED', 'FAILED', 'CANCELLED'
    pub execution_time_ms: Option<f64>,
    pub row_count: Option<i32>,
    pub error_message: Option<String>,
    pub cancel_requested: bool,
    pub executed_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl QueryExecutionRecord {
    pub fn execution_status(
        &self,
    ) -> Result<crate::domain::query_execution::ExecutionStatus, String> {
        self.status.parse()
    }

    pub fn query_purpose(&self) -> Result<crate::domain::query_execution::QueryPurpose, String> {
        self.purpose.parse()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryExecutionTaskRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_provider: Option<String>,
    pub environment_db_path: Option<String>,
    pub sql_text: String,
    pub status: String,
    pub cancel_requested: bool,
}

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
pub trait QueryCancellation: Send {
    async fn cancelled(self: Box<Self>);
}

#[async_trait::async_trait]
pub trait QueryExecutionRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecutionRecord>, String>;
    async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecutionRecord>, String>;
    async fn result(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, String>;
    async fn cancel(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecutionRecord>, String>;
    async fn submit(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecutionRecord, String>;
    async fn find_task(
        &self,
        execution_id: Uuid,
    ) -> Result<Option<QueryExecutionTaskRecord>, String>;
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
pub trait QueryEngineExecutor: Send + Sync {
    async fn execute_query(
        &self,
        provider: &str,
        db_path: &str,
        sql: &str,
        cancellation: Option<Box<dyn QueryCancellation>>,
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
