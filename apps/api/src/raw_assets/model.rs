use std::fmt;
use std::path::Path;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::job_status::JobStatus;

/// Supported tabular and archive raw asset formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RawAssetFormat {
    Csv,
    Jsonl,
    Parquet,
    Sqlite,
    Zip,
}

impl RawAssetFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Csv => "CSV",
            Self::Jsonl => "JSONL",
            Self::Parquet => "PARQUET",
            Self::Sqlite => "SQLITE",
            Self::Zip => "ZIP",
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
        match ext.as_str() {
            "csv" => Some(Self::Csv),
            "jsonl" | "ndjson" => Some(Self::Jsonl),
            "parquet" => Some(Self::Parquet),
            "sqlite" | "sqlite3" | "db" => Some(Self::Sqlite),
            "zip" => Some(Self::Zip),
            _ => None,
        }
    }

    pub fn is_tabular(&self) -> bool {
        matches!(self, Self::Csv | Self::Jsonl | Self::Parquet | Self::Sqlite)
    }

    pub fn is_archive(&self) -> bool {
        matches!(self, Self::Zip)
    }
}

impl fmt::Display for RawAssetFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for RawAssetFormat {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "CSV" => Ok(Self::Csv),
            "JSONL" | "NDJSON" => Ok(Self::Jsonl),
            "PARQUET" => Ok(Self::Parquet),
            "SQLITE" | "SQLITE3" | "DB" => Ok(Self::Sqlite),
            "ZIP" => Ok(Self::Zip),
            other => Err(format!("Unsupported raw format: '{other}'")),
        }
    }
}

pub fn supported_format(path: &Path) -> Option<&'static str> {
    RawAssetFormat::from_path(path).map(|f| f.as_str())
}

/// Type-safe validated raw asset filename.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RawAssetName(String);

impl RawAssetName {
    pub fn new(raw: &str) -> Result<Self, String> {
        let name = raw.trim();
        if name.is_empty() {
            return Err("File name cannot be empty".to_string());
        }
        if name.contains(['/', '\\']) || name == "." || name == ".." {
            return Err("Invalid file name: directory traversal is forbidden".to_string());
        }
        if name.len() > 255 {
            return Err("File name must be 255 characters or shorter".to_string());
        }
        Ok(Self(name.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl AsRef<str> for RawAssetName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RawAssetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for RawAssetName {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl TryFrom<String> for RawAssetName {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl TryFrom<&str> for RawAssetName {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

/// Helper function to validate safe file name.
pub fn safe_file_name(name: &str) -> Result<&str, String> {
    (!name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != "..")
        .then_some(name)
        .ok_or_else(|| "Invalid file name".to_string())
}

/// Supported raw asset import sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportProvider {
    DirectUpload {
        file_name: String,
    },
    Kaggle {
        dataset_ref: String,
        file_name: Option<String>,
        source_metadata: serde_json::Value,
    },
    GoogleDrive {
        file_id: String,
        file_name: Option<String>,
        source_metadata: serde_json::Value,
    },
    Url {
        source_host: String,
        file_name: String,
        imported_at: chrono::DateTime<chrono::Utc>,
    },
}

impl ImportProvider {
    pub fn provider_type_name(&self) -> &'static str {
        match self {
            Self::DirectUpload { .. } => "DIRECT_UPLOAD",
            Self::Kaggle { .. } => "KAGGLE",
            Self::GoogleDrive { .. } => "GOOGLE_DRIVE",
            Self::Url { .. } => "URL",
        }
    }

    pub fn file_name(&self) -> Option<&str> {
        match self {
            Self::DirectUpload { file_name } | Self::Url { file_name, .. } => Some(file_name.as_str()),
            Self::Kaggle { file_name, .. } | Self::GoogleDrive { file_name, .. } => {
                file_name.as_deref()
            }
        }
    }

    pub fn metadata(&self) -> serde_json::Value {
        match self {
            Self::DirectUpload { .. } => serde_json::json!({}),
            Self::Url { source_host, file_name, imported_at } => serde_json::json!({
                "source_host": source_host,
                "file_name": file_name,
                "imported_at": imported_at,
            }),
            Self::Kaggle {
                dataset_ref,
                source_metadata,
                ..
            } => {
                let mut meta = source_metadata.clone();
                if let serde_json::Value::Object(ref mut map) = meta {
                    map.insert(
                        "dataset_ref".to_string(),
                        serde_json::Value::String(dataset_ref.clone()),
                    );
                }
                meta
            }
            Self::GoogleDrive {
                file_id,
                source_metadata,
                ..
            } => {
                let mut meta = source_metadata.clone();
                if let serde_json::Value::Object(ref mut map) = meta {
                    map.insert(
                        "file_id".to_string(),
                        serde_json::Value::String(file_id.clone()),
                    );
                }
                meta
            }
        }
    }
}

/// Backward compatibility alias.
pub type ImportSource = ImportProvider;

/// RawFile entity representing a stored data file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawFile {
    pub id: Uuid,
    pub asset_id: Uuid,
    pub original_file_name: String,
    pub storage_path: String,
    pub file_size_bytes: i64,
    pub row_count: Option<i64>,
    pub created_at: DateTime<Utc>,
}

impl Serialize for RawFile {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("RawFile", 6)?;
        state.serialize_field("id", &self.id)?;
        state.serialize_field("raw_asset_id", &self.asset_id)?;
        state.serialize_field("relative_path", &self.original_file_name)?;
        state.serialize_field(
            "format",
            &self.format().map_or("CSV".to_string(), |f| f.to_string()),
        )?;
        state.serialize_field("size_bytes", &self.file_size_bytes)?;
        state.serialize_field("created_at", &self.created_at)?;
        state.end()
    }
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
        RawAssetFormat::from_path(Path::new(&self.original_file_name))
    }
}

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
    #[allow(clippy::too_many_arguments)]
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

/// Remote file entry reported in Kaggle dataset metadata.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct KaggleRemoteFile {
    pub name: String,
    pub size_bytes: Option<u64>,
}

impl KaggleRemoteFile {
    pub fn new(name: &str, size_bytes: Option<u64>) -> Result<Self, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("File name cannot be empty".to_string());
        }
        Ok(Self {
            name: trimmed.to_string(),
            size_bytes,
        })
    }
}

/// Search result item from Kaggle dataset listing.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct KaggleSearchResult {
    pub dataset_ref: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub url: String,
    pub license_name: Option<String>,
    pub version: Option<String>,
    pub files: Vec<KaggleRemoteFile>,
}

impl KaggleSearchResult {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        dataset_ref: &str,
        title: &str,
        subtitle: Option<&str>,
        url: &str,
        license_name: Option<&str>,
        version: Option<&str>,
        files: Vec<KaggleRemoteFile>,
    ) -> Result<Self, String> {
        let trimmed_ref = dataset_ref.trim();
        if trimmed_ref.is_empty() {
            return Err("Dataset reference cannot be empty".to_string());
        }
        Ok(Self {
            dataset_ref: trimmed_ref.to_string(),
            title: title.trim().to_string(),
            subtitle: subtitle
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            url: url.trim().to_string(),
            license_name: license_name
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            version: version
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            files,
        })
    }
}

/// Kaggle raw dataset import asynchronous job entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow)]
pub struct KaggleImportJob {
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

impl KaggleImportJob {
    pub fn job_status(&self) -> Result<JobStatus, String> {
        self.status.parse()
    }
}

/// Google Drive raw file import asynchronous job entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow)]
pub struct GoogleDriveImportJob {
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

impl GoogleDriveImportJob {
    pub fn job_status(&self) -> Result<JobStatus, String> {
        self.status.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_and_empty_names() {
        assert!(RawAssetName::new("").is_err());
        assert!(RawAssetName::new("../secrets.csv").is_err());
        assert!(RawAssetName::new("nested/file.csv").is_err());
        assert!(RawAssetName::new(".").is_err());
        assert!(RawAssetName::new("..").is_err());
        assert!(safe_file_name("../secrets.csv").is_err());
        assert!(safe_file_name("nested/file.csv").is_err());
        assert_eq!(safe_file_name("source.csv").unwrap(), "source.csv");

        let name = RawAssetName::new("  sales_2026.csv  ").unwrap();
        assert_eq!(name.as_str(), "sales_2026.csv");
        assert_eq!(name.to_string(), "sales_2026.csv");
    }

    #[test]
    fn recognizes_supported_raw_asset_formats() {
        assert_eq!(supported_format(Path::new("data.CSV")), Some("CSV"));
        assert_eq!(supported_format(Path::new("data.ndjson")), Some("JSONL"));
        assert_eq!(supported_format(Path::new("archive.zip")), Some("ZIP"));
        assert_eq!(supported_format(Path::new("data.txt")), None);

        assert_eq!(
            RawAssetFormat::from_path(Path::new("file.parquet")),
            Some(RawAssetFormat::Parquet)
        );
        assert_eq!(
            RawAssetFormat::from_path(Path::new("file.db")),
            Some(RawAssetFormat::Sqlite)
        );
    }

    #[test]
    fn constructs_raw_file_and_asset_aggregate() {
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
            vec![file],
            Utc::now(),
        )
        .unwrap();

        assert!(asset.is_archive());
        assert_eq!(asset.file_count(), 1);
    }

    #[test]
    fn test_kaggle_remote_file_and_search_result() {
        let file = KaggleRemoteFile::new("data.csv", Some(1024)).unwrap();
        assert_eq!(file.name, "data.csv");
        assert_eq!(file.size_bytes, Some(1024));

        let res = KaggleSearchResult::new(
            "owner/dataset",
            "Dataset Title",
            Some("Description"),
            "https://kaggle.com/...",
            None,
            Some("v1"),
            vec![file],
        )
        .unwrap();

        assert_eq!(res.dataset_ref, "owner/dataset");
        assert_eq!(res.files.len(), 1);
    }

    #[test]
    fn test_import_job_properties() {
        let kaggle_job = KaggleImportJob {
            id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            raw_asset_id: None,
            status: "QUEUED".to_string(),
            dataset_ref: "owner/dataset".to_string(),
            file_name: "data.csv".to_string(),
            display_name: "Dataset".to_string(),
            description: None,
            source_metadata: serde_json::json!({}),
            bytes_downloaded: 0,
            max_bytes: 1048576,
            terms_acknowledged_at: Utc::now(),
            error_message: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
        };
        assert_eq!(kaggle_job.job_status().unwrap(), JobStatus::Queued);

        let drive_job = GoogleDriveImportJob {
            id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            raw_asset_id: None,
            status: "COMPLETED".to_string(),
            file_id: "drive-123".to_string(),
            file_name: "sales.csv".to_string(),
            display_name: "Sales Data".to_string(),
            description: None,
            source_metadata: serde_json::json!({}),
            bytes_downloaded: 2048,
            max_bytes: 10485760,
            error_message: None,
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: Some(Utc::now()),
        };
        assert_eq!(drive_job.job_status().unwrap(), JobStatus::Completed);
    }
}
