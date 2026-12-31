use crate::datasets::materialization::*;
use uuid::Uuid;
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
        event_ids: &[Uuid],
        scope: &LakeRefreshScope,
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
