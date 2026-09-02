//! Raw asset external import provider sources and provenance.

use serde::{Deserialize, Serialize};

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
}

impl ImportProvider {
    pub fn provider_type_name(&self) -> &'static str {
        match self {
            Self::DirectUpload { .. } => "DIRECT_UPLOAD",
            Self::Kaggle { .. } => "KAGGLE",
            Self::GoogleDrive { .. } => "GOOGLE_DRIVE",
        }
    }

    pub fn file_name(&self) -> Option<&str> {
        match self {
            Self::DirectUpload { file_name } => Some(file_name.as_str()),
            Self::Kaggle { file_name, .. } | Self::GoogleDrive { file_name, .. } => {
                file_name.as_deref()
            }
        }
    }
}

/// Backward compatibility alias.
pub type ImportSource = ImportProvider;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_properties() {
        let kaggle = ImportProvider::Kaggle {
            dataset_ref: "owner/dataset".to_string(),
            file_name: Some("data.csv".to_string()),
            source_metadata: serde_json::json!({}),
        };
        assert_eq!(kaggle.provider_type_name(), "KAGGLE");
        assert_eq!(kaggle.file_name(), Some("data.csv"));
    }
}
