//! RawAsset aggregate root representing an uploaded or imported batch of data.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::raw_assets::{
    file::RawFile, format::RawAssetFormat, name::RawAssetName, provider::ImportProvider,
};

/// RawAsset aggregate root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawAsset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub original_file_name: RawAssetName,
    pub storage_path: String,
    pub file_size_bytes: i64,
    pub format: RawAssetFormat,
    pub provider: ImportProvider,
    pub files: Vec<RawFile>,
    pub created_at: DateTime<Utc>,
}

impl RawAsset {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        original_file_name: RawAssetName,
        storage_path: impl Into<String>,
        file_size_bytes: i64,
        format: RawAssetFormat,
        provider: ImportProvider,
        files: Vec<RawFile>,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        if file_size_bytes < 0 {
            return Err("File size cannot be negative".to_string());
        }

        Ok(Self {
            id,
            workspace_id,
            original_file_name,
            storage_path: storage_path.into(),
            file_size_bytes,
            format,
            provider,
            files,
            created_at,
        })
    }

    pub fn is_archive(&self) -> bool {
        self.format.is_archive()
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn add_file(&mut self, file: RawFile) {
        self.files.push(file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructs_raw_asset_aggregate() {
        let asset = RawAsset::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            RawAssetName::new("data.zip").unwrap(),
            "raw/data.zip",
            2048,
            RawAssetFormat::Zip,
            ImportProvider::DirectUpload {
                file_name: "data.zip".to_string(),
            },
            vec![],
            Utc::now(),
        )
        .unwrap();

        assert!(asset.is_archive());
        assert_eq!(asset.file_count(), 0);
    }
}
