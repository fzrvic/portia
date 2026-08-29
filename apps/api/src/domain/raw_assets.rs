use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

/// Supported tabular/file raw asset formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RawAssetFormat {
    Csv,
    Jsonl,
    Parquet,
    Sqlite,
}

impl RawAssetFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Csv => "CSV",
            Self::Jsonl => "JSONL",
            Self::Parquet => "PARQUET",
            Self::Sqlite => "SQLITE",
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        match path
            .extension()?
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str()
        {
            "csv" => Some(Self::Csv),
            "jsonl" | "ndjson" => Some(Self::Jsonl),
            "parquet" => Some(Self::Parquet),
            "sqlite" | "sqlite3" | "db" => Some(Self::Sqlite),
            _ => None,
        }
    }

    pub fn is_tabular(&self) -> bool {
        matches!(self, Self::Csv | Self::Jsonl | Self::Parquet | Self::Sqlite)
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
            other => Err(format!("Unsupported raw format: '{other}'")),
        }
    }
}

/// Raw asset import sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportSource {
    DirectUpload {
        file_name: String,
    },
    Kaggle {
        dataset_ref: String,
        file_name: Option<String>,
    },
    GoogleDrive {
        file_id: String,
        file_name: Option<String>,
    },
}

pub fn safe_file_name(name: &str) -> Result<&str, String> {
    (!name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != "..")
        .then_some(name)
        .ok_or_else(|| "Invalid file name".to_string())
}

pub fn supported_format(path: &Path) -> Option<&'static str> {
    RawAssetFormat::from_path(path).map(|f| f.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn rejects_unsafe_file_names() {
        assert!(safe_file_name("../secrets.csv").is_err());
        assert!(safe_file_name("nested/file.csv").is_err());
        assert_eq!(safe_file_name("source.csv").unwrap(), "source.csv");
    }

    #[test]
    fn recognizes_supported_raw_asset_formats() {
        assert_eq!(supported_format(Path::new("data.CSV")), Some("CSV"));
        assert_eq!(supported_format(Path::new("data.ndjson")), Some("JSONL"));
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
}
