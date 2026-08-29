//! Workspace domain models, entities, and validation invariants.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Validate workspace name input.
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

/// Workspace entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Workspace {
    pub fn new(
        id: Uuid,
        name: &str,
        description: Option<&str>,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        let valid_name = validate_workspace_name(name)?;
        Ok(Self {
            id,
            name: valid_name,
            description: description
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty()),
            created_at,
        })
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
    fn creates_valid_workspace_entity() {
        let ws =
            Workspace::new(Uuid::new_v4(), " Analytics ", Some(" Main DB "), Utc::now()).unwrap();
        assert_eq!(ws.name, "Analytics");
        assert_eq!(ws.description, Some("Main DB".to_string()));
    }
}
