use super::super::model::QueryExecution;
use super::super::model::QueryExecutionTask;
use uuid::Uuid;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait QueryExecutionRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, String>;
    async fn get(&self, workspace_id: Uuid, job_id: Uuid)
        -> Result<Option<QueryExecution>, String>;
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
        execution_id: Uuid,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecution, String>;
    async fn find_task(&self, execution_id: Uuid) -> Result<Option<QueryExecutionTask>, String>;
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
