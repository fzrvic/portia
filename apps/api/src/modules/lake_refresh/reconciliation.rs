use crate::modules::{environments::ProviderType, lake::DatasetTableMembership};
use uuid::Uuid;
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
