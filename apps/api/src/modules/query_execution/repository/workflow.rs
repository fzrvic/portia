use uuid::Uuid;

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
