use uuid::Uuid;

#[async_trait::async_trait]
pub trait LakeWorkflowLauncher: Send + Sync {
    async fn start_ingestion(&self, workspace_id: Uuid, job_id: Uuid) -> Result<(), String>;
}
