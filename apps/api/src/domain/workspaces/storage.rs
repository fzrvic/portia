//! Storage location domain model.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Storage location attached to a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageLocation {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub engine_id: Option<Uuid>,
    pub name: String,
    pub storage_type: String, // 'BACKEND_FILE', 'S3'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl StorageLocation {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        engine_id: Option<Uuid>,
        name: &str,
        storage_type: &str,
        config: serde_json::Value,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        if id.is_nil() {
            return Err("Storage ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err("Storage name cannot be empty".to_string());
        }
        Ok(Self {
            id,
            workspace_id,
            engine_id,
            name: trimmed_name.to_string(),
            storage_type: storage_type.trim().to_uppercase(),
            config,
            created_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_storage_location_creation() {
        let storage = StorageLocation::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            None,
            " File Storage ",
            "backend_file",
            serde_json::json!({}),
            Utc::now(),
        )
        .unwrap();

        assert_eq!(storage.name, "File Storage");
        assert_eq!(storage.storage_type, "BACKEND_FILE");
    }
}
