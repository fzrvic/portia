use super::model::WorkspaceDeletionInventory;
use uuid::Uuid;

#[async_trait::async_trait]
pub trait WorkspaceStorageCleaner: Send + Sync {
    async fn cleanup_workspace_storage(
        &self,
        workspace_id: Uuid,
        files: &WorkspaceDeletionInventory,
    ) -> Result<(), String>;
}
