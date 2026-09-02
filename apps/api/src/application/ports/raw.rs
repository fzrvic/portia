//! Raw assets application port.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::raw_assets::{ImportProvider, RawAsset, RawAssetFormat, RawAssetName, RawFile};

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

impl RawAssetRecord {
    /// Convert this record into a rich domain RawAsset aggregate root.
    pub fn to_domain(&self, files: Vec<RawFile>) -> Result<RawAsset, String> {
        let name = RawAssetName::new(&self.name)?;
        let format = RawAssetFormat::from_path(std::path::Path::new(&self.original_path))
            .unwrap_or(RawAssetFormat::Csv);
        let provider = match self.source_type.to_ascii_uppercase().as_str() {
            "KAGGLE" => ImportProvider::Kaggle {
                dataset_ref: self
                    .metadata
                    .get("dataset_ref")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                file_name: Some(self.name.clone()),
                source_metadata: self.metadata.clone(),
            },
            "GOOGLE_DRIVE" => ImportProvider::GoogleDrive {
                file_id: self
                    .metadata
                    .get("file_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                file_name: Some(self.name.clone()),
                source_metadata: self.metadata.clone(),
            },
            _ => ImportProvider::DirectUpload {
                file_name: self.name.clone(),
            },
        };
        let total_size: i64 = files.iter().map(|f| f.file_size_bytes).sum();

        RawAsset::new(
            self.id,
            self.workspace_id,
            name,
            &self.original_path,
            total_size,
            format,
            provider,
            files,
            self.created_at,
        )
    }
}

impl From<&RawAsset> for RawAssetRecord {
    fn from(asset: &RawAsset) -> Self {
        Self {
            id: asset.id,
            workspace_id: asset.workspace_id,
            name: asset.original_file_name.as_str().to_string(),
            description: None,
            source_type: asset.provider.provider_type_name().to_string(),
            original_path: asset.storage_path.clone(),
            metadata: serde_json::json!({}),
            created_at: asset.created_at,
        }
    }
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

impl RawFileRecord {
    /// Convert this record into a rich domain RawFile entity.
    pub fn to_domain(&self) -> Result<RawFile, String> {
        RawFile::new(
            self.id,
            self.raw_asset_id,
            &self.relative_path,
            &self.relative_path,
            self.size_bytes,
            None,
            self.created_at,
        )
    }
}

impl From<&RawFile> for RawFileRecord {
    fn from(file: &RawFile) -> Self {
        Self {
            id: file.id,
            raw_asset_id: file.asset_id,
            relative_path: file.original_file_name.clone(),
            format: file.format().map_or("CSV".to_string(), |f| f.to_string()),
            size_bytes: file.file_size_bytes,
            created_at: file.created_at,
        }
    }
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
