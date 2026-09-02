//! Workspace application port and repository boundaries.

use uuid::Uuid;

pub use crate::domain::workspaces::{
    QueryEngine, StorageLocation, User, Workspace, WorkspaceDeletionInventory, WorkspaceDetails,
};

// Transitional type aliases for backwards compatibility
pub type UserRecord = User;
pub type WorkspaceRecord = Workspace;
pub type QueryEngineRecord = QueryEngine;
pub type StorageRecord = StorageLocation;
pub type WorkspaceDetailsRecord = WorkspaceDetails;
pub type WorkspaceFilesRecord = WorkspaceDeletionInventory;

#[async_trait::async_trait]
pub trait WorkspaceRepository: Send + Sync {
    async fn default_user(&self) -> Result<Option<User>, String>;
    async fn list(&self) -> Result<Vec<Workspace>, String>;
    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Workspace>, String>;
    async fn create_for_user(
        &self,
        user_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Workspace, String>;
    async fn create_for_default_user(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<Workspace>, String>;
    async fn details(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDetails>, String>;
    async fn delete(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDeletionInventory>, String>;
    async fn seed_default_data(&self) -> Result<(), String>;
}

#[async_trait::async_trait]
pub trait WorkspaceStorageCleaner: Send + Sync {
    async fn cleanup_workspace_storage(
        &self,
        workspace_id: Uuid,
        files: &WorkspaceDeletionInventory,
    ) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::{WorkspaceRepository, WorkspaceStorageCleaner};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_workspace_repo(_: Option<&dyn WorkspaceRepository>) {}
        accepts_workspace_repo(None);
    }

    #[test]
    fn storage_cleaner_contract_supports_trait_object_injection() {
        fn accepts_storage_cleaner(_: Option<&dyn WorkspaceStorageCleaner>) {}
        accepts_storage_cleaner(None);
    }
}
