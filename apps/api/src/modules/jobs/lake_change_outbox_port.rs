//! Lake change transactional outbox application port.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::modules::lake::LakeChangeEvent;

#[derive(Debug, Clone)]
pub struct LakeChangeOutboxEvent {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// Deletion events retain producer lineage after the Lake table no longer exists.
    pub lake_table_id: Option<Uuid>,
    pub change_type: String,
    pub producer_type: String,
    pub producer_id: Option<Uuid>,
    pub producer_revision_id: Option<Uuid>,
    pub materialization_run_id: Option<Uuid>,
    pub lake_revision: i64,
    pub created_at: DateTime<Utc>,
    pub dispatched_at: Option<DateTime<Utc>>,
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeChangeOutboxRepository: Send + Sync {
    async fn record_event(&self, event: &LakeChangeEvent) -> Result<(), String>;
    async fn pending_workspaces(&self, limit: i64) -> Result<Vec<Uuid>, String>;
    async fn claim_workspace(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<LakeChangeOutboxEvent>, String>;
    /// Releases events when a competing dispatcher already owns an active refresh job.
    async fn release(&self, event_ids: &[Uuid]) -> Result<(), String>;
    async fn acknowledge(&self, event_ids: &[Uuid]) -> Result<(), String>;
    async fn max_revision(&self, event_ids: &[Uuid]) -> Result<i64, String>;
}

#[cfg(test)]
mod tests {
    use super::LakeChangeOutboxRepository;

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_repo(_: Option<&dyn LakeChangeOutboxRepository>) {}
        accepts_repo(None);
    }
}
