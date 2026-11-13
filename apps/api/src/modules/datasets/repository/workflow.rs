use uuid::Uuid;

#[async_trait::async_trait]
pub trait DatasetWorkflowLauncher: Send + Sync {
    async fn start_reconciliation(&self, workspace_id: Uuid, job_id: Uuid) -> Result<(), String>;
}
