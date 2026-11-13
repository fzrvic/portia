use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait RawStorageManager: Send + Sync {
    fn asset_dir(&self, asset_id: Uuid) -> PathBuf;
    fn original_path(&self, asset_id: Uuid, file_name: &str) -> Result<PathBuf, String>;
    fn max_upload_bytes(&self) -> usize;
    async fn unpack_or_copy(&self, asset_id: Uuid, original: &Path) -> Result<(), String>;
    async fn is_archive(&self, original: &Path) -> Result<bool, String>;
    async fn discover_files(&self, asset_id: Uuid) -> Result<Vec<(String, String, i64)>, String>;
    async fn hydrate_asset(&self, asset_id: Uuid) -> Result<(), String>;
    async fn upload_asset(&self, asset_id: Uuid) -> Result<(), String>;
    async fn delete_asset(&self, asset_id: Uuid) -> Result<(), String>;
    async fn remove_asset_dir(&self, asset_id: Uuid) -> Result<(), String>;
}
