//! Kaggle remote file and dataset search result domain models.

use serde::{Deserialize, Serialize};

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
            subtitle: subtitle.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            url: url.trim().to_string(),
            license_name: license_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            version: version.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            files,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
