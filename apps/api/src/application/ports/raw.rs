//! Raw assets application port.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawAssetRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub source_type: String,
    pub original_path: String,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawFileRecord {
    pub id: Uuid,
    pub raw_asset_id: Uuid,
    pub relative_path: String,
    pub format: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct KaggleFileRecord {
    pub name: String,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct KaggleSearchResultRecord {
    pub dataset_ref: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub url: String,
    pub license_name: Option<String>,
    pub version: Option<String>,
    pub files: Vec<KaggleFileRecord>,
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait RawRepository: Send + Sync {
    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAssetRecord>, String>;
    async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFileRecord>, String>;
    async fn find_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAssetRecord>, String>;
    async fn get_raw_files_by_ids(
        &self,
        workspace_id: Uuid,
        file_ids: &[Uuid],
    ) -> Result<Vec<RawFileRecord>, String>;
    async fn create_raw_asset(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        source_type: &str,
        original_path: String,
        metadata: serde_json::Value,
        files: Vec<(String, String, i64)>,
    ) -> Result<RawAssetRecord, String>;
    async fn delete_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait RawStorageManager: Send + Sync {
    fn asset_dir(&self, asset_id: Uuid) -> std::path::PathBuf;
    fn original_path(&self, asset_id: Uuid, file_name: &str) -> Result<std::path::PathBuf, String>;
    fn max_upload_bytes(&self) -> usize;
    async fn unpack_or_copy(
        &self,
        asset_id: Uuid,
        original: &std::path::Path,
    ) -> Result<(), String>;
    async fn is_archive(&self, original: &std::path::Path) -> Result<bool, String>;
    async fn discover_files(&self, asset_id: Uuid) -> Result<Vec<(String, String, i64)>, String>;
    async fn hydrate_asset(&self, asset_id: Uuid) -> Result<(), String>;
    async fn upload_asset(&self, asset_id: Uuid) -> Result<(), String>;
    async fn delete_asset(&self, asset_id: Uuid) -> Result<(), String>;
    async fn remove_asset_dir(&self, asset_id: Uuid) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::{RawRepository, RawStorageManager};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_repo(_: Option<&dyn RawRepository>) {}
        fn accepts_storage(_: Option<&dyn RawStorageManager>) {}
        accepts_repo(None);
        accepts_storage(None);
    }
}
