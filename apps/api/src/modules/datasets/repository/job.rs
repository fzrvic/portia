use super::super::model::DatasetReconciliationJob;
use uuid::Uuid;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait DatasetJobRepository: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    async fn create_reconciliation_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        dataset_id: Uuid,
        operation: &str,
        name: Option<String>,
        description: Option<String>,
        table_ids: Vec<Uuid>,
        workflow_id: String,
    ) -> Result<DatasetReconciliationJob, String>;
    async fn fail_reconciliation_job(&self, id: Uuid, error: &str) -> Result<(), String>;
    async fn get_dataset_reconciliation_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String>;
    async fn start_reconciliation_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String>;
    async fn complete_reconciliation_job(&self, id: Uuid) -> Result<(), String>;
    async fn find_reconciliation_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String>;
}
