//! RawFile entity representing an individual tabular file within an ingested raw asset.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::raw_assets::format::RawAssetFormat;

/// RawFile entity representing a stored data file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawFile {
    pub id: Uuid,
    pub asset_id: Uuid,
    pub original_file_name: String,
    pub storage_path: String,
    pub file_size_bytes: i64,
    pub row_count: Option<i64>,
    pub created_at: DateTime<Utc>,
}

impl RawFile {
    pub fn new(
        id: Uuid,
        asset_id: Uuid,
        original_file_name: impl Into<String>,
        storage_path: impl Into<String>,
        file_size_bytes: i64,
        row_count: Option<i64>,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        let original_file_name = original_file_name.into();
        let storage_path = storage_path.into();

        if original_file_name.trim().is_empty() {
            return Err("File name cannot be empty".to_string());
        }
        if file_size_bytes < 0 {
            return Err("File size cannot be negative".to_string());
        }

        Ok(Self {
            id,
            asset_id,
            original_file_name,
            storage_path,
            file_size_bytes,
            row_count,
            created_at,
        })
    }

    pub fn format(&self) -> Option<RawAssetFormat> {
        RawAssetFormat::from_path(std::path::Path::new(&self.original_file_name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructs_raw_file_and_detects_format() {
        let file = RawFile::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "transactions.parquet",
            "assets/123/transactions.parquet",
            1024,
            Some(50),
            Utc::now(),
        )
        .unwrap();

        assert_eq!(file.format(), Some(RawAssetFormat::Parquet));
        assert_eq!(file.file_size_bytes, 1024);
        assert_eq!(file.row_count, Some(50));
    }
}
