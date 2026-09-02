//! Google Drive raw asset import job domain model.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::status::JobStatus;

/// Google Drive raw file import asynchronous job entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoogleDriveImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_asset_id: Option<Uuid>,
    pub status: String,
    pub file_id: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub bytes_downloaded: i64,
    pub max_bytes: i64,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl GoogleDriveImportJob {
    pub fn job_status(&self) -> Result<JobStatus, String> {
        self.status.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_google_drive_import_job_properties() {
        let job = GoogleDriveImportJob {
            id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            raw_asset_id: None,
            status: "COMPLETED".to_string(),
            file_id: "drive-123".to_string(),
            file_name: "sales.csv".to_string(),
            display_name: "Sales Data".to_string(),
            description: None,
            source_metadata: serde_json::json!({}),
            bytes_downloaded: 2048,
            max_bytes: 10485760,
            error_message: None,
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: Some(Utc::now()),
        };

        assert_eq!(job.job_status().unwrap(), JobStatus::Completed);
    }
}
