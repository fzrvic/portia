//! Workspace Lake refresh application port.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::workflows::workspace_lake_refresh::WorkspaceLakeRefreshInput;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceLakeRefreshJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnvironmentLakeRefreshState {
    pub environment_id: Uuid,
    pub environment_name: String,
    pub provider_type: String,
    pub applied_lake_revision: i64,
    pub refresh_job_id: Uuid,
    pub applied_at: DateTime<Utc>,
}

#[async_trait::async_trait]
pub trait WorkspaceLakeRefreshRepository: Send + Sync {
    async fn active_for_workspace(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<WorkspaceLakeRefreshJob>, String>;
    async fn create_or_find_active(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
        workflow_id: &str,
    ) -> Result<WorkspaceLakeRefreshJob, String>;
    async fn start(&self, job_id: Uuid) -> Result<Option<WorkspaceLakeRefreshJob>, String>;
    async fn complete(&self, job_id: Uuid) -> Result<(), String>;
    async fn fail(&self, job_id: Uuid, error: &str) -> Result<(), String>;
    async fn record_applied_revision(
        &self,
        job_id: Uuid,
        environment_ids: &[Uuid],
        lake_revision: i64,
    ) -> Result<(), String>;
    async fn list_applied_revisions(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<EnvironmentLakeRefreshState>, String>;
}

/// Application port for starting the asynchronous workspace Lake refresh use case.
/// Temporal is one adapter; application coordination does not depend on it.
#[async_trait::async_trait]
pub trait WorkspaceLakeRefreshStarter: Send + Sync {
    async fn start_workspace_lake_refresh(
        &self,
        input: WorkspaceLakeRefreshInput,
    ) -> Result<String, String>;
}

#[cfg(test)]
mod tests {
    use super::{WorkspaceLakeRefreshRepository, WorkspaceLakeRefreshStarter};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_repo(_: Option<&dyn WorkspaceLakeRefreshRepository>) {}
        accepts_repo(None);
    }

    #[test]
    fn starter_contract_supports_trait_object_injection() {
        fn accepts_starter(_: Option<&dyn WorkspaceLakeRefreshStarter>) {}
        accepts_starter(None);
    }
}
