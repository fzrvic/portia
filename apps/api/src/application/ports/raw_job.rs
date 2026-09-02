//! Raw Kaggle dataset import job application port.

use uuid::Uuid;

pub use crate::domain::jobs::{ImportProgress, KaggleImportJob};

// Transitional type aliases for backwards compatibility
pub type DatasetImportJobRecord = KaggleImportJob;
pub type KaggleImportJobRecord = KaggleImportJob;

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
    ) -> Result<KaggleImportJob, String>;
    async fn get_kaggle_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<KaggleImportJob>, String>;
    async fn fail_kaggle_import_job(&self, job_id: Uuid, error: &str) -> Result<(), String>;
    async fn start_kaggle_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<KaggleImportJob>, String>;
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
