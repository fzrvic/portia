//! Dataset persistence and reconciliation jobs application port.

use uuid::Uuid;

use crate::domain::datasets::Dataset;
pub use crate::domain::jobs::DatasetReconciliationJob;

// Transitional type alias for backwards compatibility
pub type DatasetReconciliationJobRecord = DatasetReconciliationJob;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait DatasetRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Dataset>, String>;
    async fn find_referencing_dataset_names(
        &self,
        workspace_id: Uuid,
        lake_table_id: Uuid,
    ) -> Result<Vec<String>, String>;
    async fn find(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<Option<Dataset>, String>;
    async fn exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String>;
    async fn create(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, String>;
    async fn update(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, String>;
    async fn delete(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<(), String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait DatasetJobRepository: Send + Sync {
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

#[async_trait::async_trait]
pub trait DatasetWorkflowLauncher: Send + Sync {
    async fn start_reconciliation(&self, workspace_id: Uuid, job_id: Uuid) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_contracts_support_trait_object_injection() {
        fn accepts_dataset_repo(_: Option<&dyn DatasetRepository>) {}
        fn accepts_job_repo(_: Option<&dyn DatasetJobRepository>) {}
        fn accepts_workflow_launcher(_: Option<&dyn DatasetWorkflowLauncher>) {}
        accepts_dataset_repo(None);
        accepts_job_repo(None);
        accepts_workflow_launcher(None);
    }
}
