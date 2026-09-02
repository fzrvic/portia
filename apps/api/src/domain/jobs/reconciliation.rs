//! Dataset reconciliation job domain model.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::datasets::{DatasetName, DatasetOperation, DatasetOperationKind};
use super::status::JobStatus;

/// Dataset reconciliation asynchronous job entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatasetReconciliationJob {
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

impl DatasetReconciliationJob {
    pub fn job_status(&self) -> Result<JobStatus, String> {
        self.status.parse()
    }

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
                let name = match self.requested_name.as_deref() {
                    Some(n) => Some(DatasetName::new(n)?),
                    None => None,
                };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dataset_reconciliation_job_to_domain_operation() {
        let job = DatasetReconciliationJob {
            id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            dataset_id: Uuid::new_v4(),
            operation: "CREATE".to_string(),
            requested_name: Some("analytics".to_string()),
            requested_description: Some("Analytics dataset".to_string()),
            requested_table_ids: serde_json::json!([]),
            workflow_id: "wf-123".to_string(),
            status: "QUEUED".to_string(),
            error_message: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
        };

        let op = job.to_domain_operation().unwrap();
        assert!(matches!(op, DatasetOperation::Create { .. }));
        assert_eq!(job.job_status().unwrap(), JobStatus::Queued);
    }
}
