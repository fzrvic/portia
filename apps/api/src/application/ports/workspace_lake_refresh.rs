use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::lake_refresh_scope::LakeRefreshScope;
use crate::domain::{environments::ProviderType, lake::DatasetTableMembership};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceLakeRefreshInput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub event_ids: Vec<Uuid>,
    pub scope: LakeRefreshScope,
}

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
#[cfg_attr(test, mockall::automock)]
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

/// Application port for reconciling, staging, and swapping environment databases.
#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeEnvironmentReconciler: Send + Sync {
    async fn reconcile_and_swap_environment(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: ProviderType,
        memberships: Vec<DatasetTableMembership>,
        preserve_unaffected_datasets: bool,
        job_id: Uuid,
    ) -> Result<EnvironmentSwapReceipt, String>;

    fn rollback_swaps(&self, receipts: &[EnvironmentSwapReceipt]) -> Result<(), String>;
    fn finalize_swaps(&self, receipts: &[EnvironmentSwapReceipt]) -> Result<(), String>;
}

/// Opaque physical swap information returned by an environment adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentSwapReceipt {
    stable_path: std::path::PathBuf,
    backup_path: Option<std::path::PathBuf>,
}

impl EnvironmentSwapReceipt {
    pub fn new(stable_path: std::path::PathBuf, backup_path: Option<std::path::PathBuf>) -> Self {
        Self {
            stable_path,
            backup_path,
        }
    }

    pub fn stable_path(&self) -> &std::path::Path {
        &self.stable_path
    }

    pub fn backup_path(&self) -> Option<&std::path::Path> {
        self.backup_path.as_deref()
    }
}

/// Application port for acquiring advisory lock during workspace lake refresh.
#[async_trait::async_trait]
pub trait WorkspaceLockGuard: Send + Sync {
    async fn release(self: Box<Self>) -> Result<(), String>;
}

/// Application port for acquiring advisory lock during workspace lake refresh.
#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait WorkspaceLockManager: Send + Sync {
    async fn acquire_workspace_lock(
        &self,
        workspace_id: Uuid,
    ) -> Result<Box<dyn WorkspaceLockGuard>, String>;
}

#[cfg(test)]
mod tests {
    use super::{
        LakeEnvironmentReconciler, WorkspaceLakeRefreshRepository, WorkspaceLakeRefreshStarter,
        WorkspaceLockManager,
    };

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_repo(_: Option<&dyn WorkspaceLakeRefreshRepository>) {}
        fn accepts_starter(_: Option<&dyn WorkspaceLakeRefreshStarter>) {}
        fn accepts_reconciler(_: Option<&dyn LakeEnvironmentReconciler>) {}
        fn accepts_lock_mgr(_: Option<&dyn WorkspaceLockManager>) {}
        accepts_repo(None);
        accepts_starter(None);
        accepts_reconciler(None);
        accepts_lock_mgr(None);
    }
}
