//! Dataset persistence and reconciliation jobs application port.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::datasets::{Dataset, DatasetName, DatasetOperation, DatasetOperationKind};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DatasetRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub table_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl DatasetRecord {
    /// Convert this record into a rich domain Dataset aggregate.
    pub fn to_domain(&self) -> Result<Dataset, String> {
        let name = DatasetName::new(&self.name)?;
        Ok(Dataset::new(
            self.id,
            self.workspace_id,
            name,
            self.description.clone(),
            self.table_ids.clone(),
            self.created_at,
        ))
    }
}

impl From<Dataset> for DatasetRecord {
    fn from(dataset: Dataset) -> Self {
        let table_ids = dataset.table_ids_vec();
        Self {
            id: dataset.id,
            workspace_id: dataset.workspace_id,
            name: dataset.name.into_inner(),
            description: dataset.description,
            table_ids,
            created_at: dataset.created_at,
        }
    }
}

impl From<&Dataset> for DatasetRecord {
    fn from(dataset: &Dataset) -> Self {
        Self {
            id: dataset.id,
            workspace_id: dataset.workspace_id,
            name: dataset.name.as_str().to_string(),
            description: dataset.description.clone(),
            table_ids: dataset.table_ids_vec(),
            created_at: dataset.created_at,
        }
    }
}

impl TryFrom<DatasetRecord> for Dataset {
    type Error = String;

    fn try_from(record: DatasetRecord) -> Result<Self, Self::Error> {
        record.to_domain()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetReconciliationJobRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub dataset_id: Uuid,
    pub operation: String,
    pub requested_name: Option<String>,
    pub requested_description: Option<String>,
    pub requested_table_ids: serde_json::Value,
    pub workflow_id: String,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl DatasetReconciliationJobRecord {
    pub fn operation_kind(&self) -> Result<DatasetOperationKind, String> {
        self.operation.parse()
    }

    pub fn to_domain_operation(&self) -> Result<DatasetOperation, String> {
        let kind: DatasetOperationKind = self.operation.parse()?;
        let table_ids: Vec<Uuid> = serde_json::from_value(self.requested_table_ids.clone())
            .unwrap_or_default();
        match kind {
            DatasetOperationKind::Create => {
                let name_str = self
                    .requested_name
                    .as_deref()
                    .ok_or_else(|| "Requested name is required for CREATE operation".to_string())?;
                let name = DatasetName::new(name_str)?;
                Ok(DatasetOperation::Create {
                    name,
                    description: self.requested_description.clone(),
                    lake_table_ids: table_ids,
                })
            }
            DatasetOperationKind::Update => {
                let name = self
                    .requested_name
                    .as_deref()
                    .map(DatasetName::new)
                    .transpose()?;
                Ok(DatasetOperation::Update {
                    name,
                    description: self.requested_description.clone(),
                    lake_table_ids: table_ids,
                })
            }
            DatasetOperationKind::Delete => Ok(DatasetOperation::Delete),
        }
    }
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait DatasetRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<DatasetRecord>, String>;
    async fn find(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
    ) -> Result<Option<DatasetRecord>, String>;
    async fn exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String>;
    async fn create(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<DatasetRecord, String>;
    async fn update(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<DatasetRecord, String>;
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
    ) -> Result<DatasetReconciliationJobRecord, String>;
    async fn fail_reconciliation_job(&self, id: Uuid, error: &str) -> Result<(), String>;
    async fn get_dataset_reconciliation_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJobRecord>, String>;
    async fn start_reconciliation_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJobRecord>, String>;
    async fn complete_reconciliation_job(&self, id: Uuid) -> Result<(), String>;
    async fn find_reconciliation_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJobRecord>, String>;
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

    #[test]
    fn record_domain_conversions() {
        let t1 = Uuid::new_v4();
        let record = DatasetRecord {
            id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            name: "sales_data".to_string(),
            description: Some("Sales records".to_string()),
            table_ids: vec![t1],
            created_at: Utc::now(),
        };

        let domain_ds = record.to_domain().unwrap();
        assert_eq!(domain_ds.name.as_str(), "sales_data");
        assert_eq!(domain_ds.table_count(), 1);

        let roundtrip: DatasetRecord = domain_ds.into();
        assert_eq!(roundtrip.name, "sales_data");
    }
}
