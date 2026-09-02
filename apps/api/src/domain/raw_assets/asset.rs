//! RawAsset aggregate root representing an uploaded or imported batch of data.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::raw_assets::{
    file::RawFile, format::RawAssetFormat, name::RawAssetName, provider::ImportProvider,
};

/// RawAsset aggregate root.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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

impl Serialize for RawAsset {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("RawAsset", 8)?;
        state.serialize_field("id", &self.id)?;
        state.serialize_field("workspace_id", &self.workspace_id)?;
        state.serialize_field("name", self.original_file_name.as_str())?;
        state.serialize_field("description", &None::<String>)?;
        state.serialize_field("source_type", self.provider.provider_type_name())?;
        state.serialize_field("original_path", &self.storage_path)?;
        state.serialize_field("metadata", &self.provider.metadata())?;
        state.serialize_field("created_at", &self.created_at)?;
        state.end()
    }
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
