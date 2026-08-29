//! Workspace application port.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRecord {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceRecord {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryEngineRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub engine_type: String, // 'DUCKDB'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub engine_id: Option<Uuid>,
    pub name: String,
    pub storage_type: String, // 'BACKEND_FILE', 'S3'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceDetailsRecord {
    pub workspace: WorkspaceRecord,
    pub engines: Vec<QueryEngineRecord>,
    pub storages: Vec<StorageRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceFilesRecord {
    pub raw_asset_ids: Vec<Uuid>,
    pub environment_ids: Vec<Uuid>,
}

#[async_trait::async_trait]
pub trait WorkspaceRepository: Send + Sync {
    async fn default_user(&self) -> Result<Option<UserRecord>, String>;
    async fn list(&self) -> Result<Vec<WorkspaceRecord>, String>;
    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<WorkspaceRecord>, String>;
    async fn create_for_user(
        &self,
        user_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<WorkspaceRecord, String>;
    async fn create_for_default_user(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<WorkspaceRecord>, String>;
    async fn details(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDetailsRecord>, String>;
    async fn delete(&self, workspace_id: Uuid) -> Result<Option<WorkspaceFilesRecord>, String>;
    async fn seed_default_data(&self) -> Result<(), String>;
}

#[async_trait::async_trait]
pub trait WorkspaceStorageCleaner: Send + Sync {
    async fn cleanup_workspace_storage(
        &self,
        workspace_id: Uuid,
        files: &WorkspaceFilesRecord,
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
