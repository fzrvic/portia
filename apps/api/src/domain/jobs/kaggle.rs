//! Kaggle raw asset import job domain model.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::status::JobStatus;

/// Kaggle raw dataset import asynchronous job entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KaggleImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_asset_id: Option<Uuid>,
    pub status: String,
    pub dataset_ref: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub bytes_downloaded: i64,
    pub max_bytes: i64,
    pub terms_acknowledged_at: DateTime<Utc>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl KaggleImportJob {
    pub fn job_status(&self) -> Result<JobStatus, String> {
        self.status.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kaggle_import_job_properties() {
        let job = KaggleImportJob {
            id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            raw_asset_id: None,
            status: "QUEUED".to_string(),
            dataset_ref: "owner/dataset".to_string(),
            file_name: "data.csv".to_string(),
            display_name: "Dataset".to_string(),
            description: None,
            source_metadata: serde_json::json!({}),
            bytes_downloaded: 0,
            max_bytes: 1048576,
            terms_acknowledged_at: Utc::now(),
            error_message: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
        };

        assert_eq!(job.job_status().unwrap(), JobStatus::Queued);
    }
}
