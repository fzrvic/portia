//! Raw assets bounded context domain models, entities, and validation invariants.

pub mod asset;
pub mod file;
pub mod format;
pub mod kaggle;
pub mod name;
pub mod provider;

pub use asset::RawAsset;
pub use file::RawFile;
pub use format::{supported_format, RawAssetFormat};
pub use kaggle::{KaggleRemoteFile, KaggleSearchResult};
pub use name::{safe_file_name, RawAssetName};
pub use provider::{ImportProvider, ImportSource};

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
