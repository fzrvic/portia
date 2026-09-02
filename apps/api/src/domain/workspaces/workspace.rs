//! Workspace aggregate root entity and validation invariants.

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

/// Generate deterministic slug from name.
pub fn slugify_workspace_name(name: &str) -> String {
    name.trim().to_lowercase().replace(' ', "-")
}

/// Workspace aggregate root entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

        assert!(Workspace::new(Uuid::nil(), user_id, "WS", None, None, Utc::now()).is_err());
        assert!(Workspace::new(Uuid::new_v4(), Uuid::nil(), "WS", None, None, Utc::now()).is_err());
    }
}
