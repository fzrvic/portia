use crate::modules::raw_assets::progress::ImportProgress;
use std::path::Path;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait KaggleImporter: Send + Sync {
    async fn download(
        &self,
        dataset_ref: &str,
        file_name: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait GoogleDriveImporter: Send + Sync {
    async fn download(
        &self,
        file_id: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String>;
}
