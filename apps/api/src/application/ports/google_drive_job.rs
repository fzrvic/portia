//! Google Drive import job application port.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::import_progress::ImportProgress;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleDriveImportJobRecord {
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

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait GoogleDriveJobRepository: Send + Sync {
    async fn create_google_drive_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        file_id: &str,
        file_name: &str,
        display_name: &str,
        description: Option<&str>,
        source_metadata: serde_json::Value,
        max_bytes: i64,
    ) -> Result<GoogleDriveImportJobRecord, String>;
    async fn get_google_drive_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJobRecord>, String>;
    async fn fail_google_drive_import_job(&self, job_id: Uuid, error: &str) -> Result<(), String>;
    async fn start_google_drive_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJobRecord>, String>;
    async fn update_google_drive_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), String>;
    async fn complete_google_drive_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), String>;
    async fn get_imported_file_count(&self, job_id: Uuid) -> Result<Option<(Uuid, usize)>, String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait GoogleDriveImporter: Send + Sync {
    async fn download(
        &self,
        file_id: &str,
        target: &std::path::Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::{GoogleDriveImporter, GoogleDriveJobRepository};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_job_repo(_: Option<&dyn GoogleDriveJobRepository>) {}
        fn accepts_importer(_: Option<&dyn GoogleDriveImporter>) {}
        accepts_job_repo(None);
        accepts_importer(None);
    }
}
