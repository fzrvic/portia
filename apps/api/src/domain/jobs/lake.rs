//! Lake import job domain model.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::status::JobStatus;

/// Lake table batch import asynchronous job entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LakeImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub raw_file_ids: serde_json::Value,
    pub table_names: serde_json::Value,
    pub created_table_ids: serde_json::Value,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl LakeImportJob {
    pub fn job_status(&self) -> Result<JobStatus, String> {
        self.status.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lake_import_job_properties() {
        let job = LakeImportJob {
            id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            workflow_id: "wf-lake-1".to_string(),
            raw_file_ids: serde_json::json!([]),
            table_names: serde_json::json!([]),
            created_table_ids: serde_json::json!([]),
            status: "PROCESSING".to_string(),
            error_message: None,
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: None,
        };

        assert_eq!(job.job_status().unwrap(), JobStatus::Processing);
    }
}
