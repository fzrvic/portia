//! Raw Kaggle dataset import job application port.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::import_progress::ImportProgress;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetImportJobRecord {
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

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait RawJobRepository: Send + Sync {
    async fn create_kaggle_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        dataset_ref: &str,
        file_name: &str,
        display_name: &str,
        description: Option<&str>,
        source_metadata: serde_json::Value,
        max_bytes: i64,
    ) -> Result<DatasetImportJobRecord, String>;
    async fn get_kaggle_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetImportJobRecord>, String>;
    async fn fail_kaggle_import_job(&self, job_id: Uuid, error: &str) -> Result<(), String>;
    async fn start_kaggle_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetImportJobRecord>, String>;
    async fn update_kaggle_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), String>;
    async fn complete_kaggle_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), String>;
    async fn get_imported_file_count(&self, job_id: Uuid) -> Result<Option<(Uuid, usize)>, String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait KaggleImporter: Send + Sync {
    async fn download(
        &self,
        dataset_ref: &str,
        file_name: &str,
        target: &std::path::Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::{KaggleImporter, RawJobRepository};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_job_repo(_: Option<&dyn RawJobRepository>) {}
        fn accepts_importer(_: Option<&dyn KaggleImporter>) {}
        accepts_job_repo(None);
        accepts_importer(None);
    }
}
