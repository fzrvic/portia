//! Workspace models, value objects, and validation invariants.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

pub fn validate_workspace_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Workspace name cannot be empty".to_string());
    }
    if trimmed.len() > 255 {
        return Err("Workspace name must be 255 characters or shorter".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn slugify_workspace_name(name: &str) -> String {
    name.trim().to_lowercase().replace(' ', "-")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

impl User {
    pub fn new(id: Uuid, email: &str, name: &str, created_at: DateTime<Utc>) -> Result<Self, String> {
        if id.is_nil() {
            return Err("User ID cannot be nil".to_string());
        }
        let trimmed_email = email.trim();
        if trimmed_email.is_empty() {
            return Err("User email cannot be empty".to_string());
        }
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err("User name cannot be empty".to_string());
        }
        Ok(Self {
            id,
            email: trimmed_email.to_string(),
            name: trimmed_name.to_string(),
            created_at,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromRow)]
pub struct Workspace {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Workspace {
    pub fn new(
        id: Uuid,
        user_id: Uuid,
        name: &str,
        slug: Option<&str>,
        description: Option<&str>,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        if id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if user_id.is_nil() {
            return Err("Workspace user_id cannot be nil".to_string());
        }
        let valid_name = validate_workspace_name(name)?;
        let valid_slug = match slug {
            Some(s) if !s.trim().is_empty() => s.trim().to_string(),
            _ => slugify_workspace_name(&valid_name),
        };

        Ok(Self {
            id,
            user_id,
            name: valid_name,
            slug: valid_slug,
            description: description
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty()),
            created_at,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromRow)]
pub struct QueryEngine {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub engine_type: String,
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl QueryEngine {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        name: &str,
        engine_type: &str,
        config: serde_json::Value,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        if id.is_nil() {
            return Err("Engine ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err("Engine name cannot be empty".to_string());
        }
        Ok(Self {
            id,
            workspace_id,
            name: trimmed_name.to_string(),
            engine_type: engine_type.trim().to_uppercase(),
            config,
            created_at,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromRow)]
pub struct StorageLocation {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub engine_id: Option<Uuid>,
    pub name: String,
    pub storage_type: String,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDetails {
    pub workspace: Workspace,
    pub engines: Vec<QueryEngine>,
    pub storages: Vec<StorageLocation>,
}

impl WorkspaceDetails {
    pub fn new(
        workspace: Workspace,
        engines: Vec<QueryEngine>,
        storages: Vec<StorageLocation>,
    ) -> Self {
        Self {
            workspace,
            engines,
            storages,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDeletionInventory {
    pub raw_asset_ids: Vec<Uuid>,
    pub environment_ids: Vec<Uuid>,
}

impl WorkspaceDeletionInventory {
    pub fn new(raw_asset_ids: Vec<Uuid>, environment_ids: Vec<Uuid>) -> Self {
        Self {
            raw_asset_ids,
            environment_ids,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.raw_asset_ids.is_empty() && self.environment_ids.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_workspace_name_invariants() {
        assert!(validate_workspace_name("").is_err());
        assert!(validate_workspace_name("   ").is_err());
        assert!(validate_workspace_name(&"x".repeat(256)).is_err());
        assert_eq!(
            validate_workspace_name(" My Workspace ").unwrap(),
            "My Workspace"
        );
    }

    #[test]
    fn creates_valid_workspace_aggregate() {
        let user_id = Uuid::new_v4();
        let ws = Workspace::new(
            Uuid::new_v4(),
            user_id,
            " Analytics Workspace ",
            None,
            Some(" Main DB "),
            Utc::now(),
        )
        .unwrap();

        assert_eq!(ws.name, "Analytics Workspace");
        assert_eq!(ws.slug, "analytics-workspace");
        assert_eq!(ws.description, Some("Main DB".to_string()));
        assert_eq!(ws.user_id, user_id);
    }

    #[test]
    fn test_user_invariants() {
        assert!(User::new(Uuid::nil(), "user@example.com", "Alice", Utc::now()).is_err());
        assert!(User::new(Uuid::new_v4(), "   ", "Alice", Utc::now()).is_err());
        assert!(User::new(Uuid::new_v4(), "user@example.com", "   ", Utc::now()).is_err());
        let user = User::new(Uuid::new_v4(), " alice@example.com ", " Alice ", Utc::now()).unwrap();
        assert_eq!(user.email, "alice@example.com");
        assert_eq!(user.name, "Alice");
    }

    #[test]
    fn test_query_engine_creation() {
        let engine = QueryEngine::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            " DuckDB Engine ",
            "duckdb",
            serde_json::json!({}),
            Utc::now(),
        )
        .unwrap();

        assert_eq!(engine.name, "DuckDB Engine");
        assert_eq!(engine.engine_type, "DUCKDB");
    }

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

    #[test]
    fn test_workspace_deletion_inventory() {
        let inv = WorkspaceDeletionInventory::new(vec![Uuid::new_v4()], vec![]);
        assert!(!inv.is_empty());
        assert_eq!(inv.raw_asset_ids.len(), 1);
        assert_eq!(inv.environment_ids.len(), 0);
    }
}
