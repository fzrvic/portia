//! DbtProject aggregate root and DbtProjectRevision models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::status::RevisionStatus;

/// Validates that a dbt project name complies with domain invariants:
/// - Must not be empty or solely whitespace
/// - Must not exceed 255 characters
pub fn validate_project_name(value: impl Into<String>) -> Result<String, String> {
    let value = value.into().trim().to_string();
    if value.is_empty() {
        Err("dbt project name cannot be empty".to_string())
    } else if value.len() > 255 {
        Err("dbt project name must be between 1 and 255 characters".to_string())
    } else {
        Ok(value)
    }
}

/// Strongly typed dbt project name value object.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DbtProjectName(String);

impl DbtProjectName {
    pub fn new(name: impl Into<String>) -> Result<Self, String> {
        let name = validate_project_name(name)?;
        Ok(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for DbtProjectName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// DbtProject aggregate root representing a dbt project draft workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbtProject {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: DbtProjectName,
    pub description: Option<String>,
    pub current_revision_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl DbtProject {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        name: DbtProjectName,
        description: Option<String>,
        current_revision_id: Option<Uuid>,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            workspace_id,
            name,
            description,
            current_revision_id,
            created_at,
            updated_at,
        }
    }

    pub fn rename(&mut self, new_name: DbtProjectName, updated_at: DateTime<Utc>) {
        self.name = new_name;
        self.updated_at = updated_at;
    }

    pub fn update_description(&mut self, description: Option<String>, updated_at: DateTime<Utc>) {
        self.description = description;
        self.updated_at = updated_at;
    }

    pub fn set_current_revision(&mut self, revision_id: Uuid, updated_at: DateTime<Utc>) {
        self.current_revision_id = Some(revision_id);
        self.updated_at = updated_at;
    }
}

/// Immutable snapshot revision of a dbt project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbtProjectRevision {
    pub id: Uuid,
    pub project_id: Uuid,
    pub revision_number: i32,
    pub storage_prefix: String,
    pub status: RevisionStatus,
    pub created_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
    pub storage_purged_at: Option<DateTime<Utc>>,
}

impl DbtProjectRevision {
    pub fn new(
        id: Uuid,
        project_id: Uuid,
        revision_number: i32,
        storage_prefix: impl Into<String>,
        status: RevisionStatus,
        created_at: DateTime<Utc>,
        published_at: Option<DateTime<Utc>>,
        storage_purged_at: Option<DateTime<Utc>>,
    ) -> Result<Self, String> {
        let storage_prefix = storage_prefix.into();
        if revision_number < 1 {
            return Err("Revision number must be positive".to_string());
        }
        if storage_prefix.trim().is_empty() {
            return Err("Storage prefix cannot be empty".to_string());
        }
        Ok(Self {
            id,
            project_id,
            revision_number,
            storage_prefix,
            status,
            created_at,
            published_at,
            storage_purged_at,
        })
    }

    pub fn initial(
        id: Uuid,
        project_id: Uuid,
        storage_prefix: impl Into<String>,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        Self::new(
            id,
            project_id,
            1,
            storage_prefix,
            RevisionStatus::Published,
            created_at,
            Some(created_at),
            None,
        )
    }

    pub fn draft(
        id: Uuid,
        project_id: Uuid,
        revision_number: i32,
        storage_prefix: impl Into<String>,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        Self::new(
            id,
            project_id,
            revision_number,
            storage_prefix,
            RevisionStatus::Draft,
            created_at,
            None,
            None,
        )
    }

    pub fn publish(&mut self, published_at: DateTime<Utc>) -> Result<(), String> {
        if !self.status.can_publish() {
            return Err(format!("Cannot publish revision in status {}", self.status));
        }
        self.status = RevisionStatus::Published;
        self.published_at = Some(published_at);
        Ok(())
    }

    pub fn mark_storage_purged(&mut self, purged_at: DateTime<Utc>) {
        self.storage_purged_at = Some(purged_at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn validates_project_names_correctly() {
        assert!(validate_project_name("").is_err());
        assert!(validate_project_name("   ").is_err());
        assert!(validate_project_name("a".repeat(256)).is_err());

        assert_eq!(validate_project_name("analytics").unwrap(), "analytics");
        assert_eq!(
            validate_project_name("  core_models  ").unwrap(),
            "core_models"
        );

        let project_name = DbtProjectName::new("my_project").unwrap();
        assert_eq!(project_name.as_str(), "my_project");
        assert_eq!(project_name.to_string(), "my_project");
    }

    #[test]
    fn dbt_project_creation_and_mutation() {
        let id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();
        let name = DbtProjectName::new("analytics").unwrap();

        let mut project = DbtProject::new(id, ws_id, name, None, None, now, now);
        assert_eq!(project.name.as_str(), "analytics");
        assert_eq!(project.current_revision_id, None);

        let rev_id = Uuid::new_v4();
        let update_time = Utc.with_ymd_and_hms(2026, 8, 28, 13, 0, 0).unwrap();
        project.set_current_revision(rev_id, update_time);
        assert_eq!(project.current_revision_id, Some(rev_id));
        assert_eq!(project.updated_at, update_time);

        let new_name = DbtProjectName::new("bi_analytics").unwrap();
        project.rename(new_name, update_time);
        assert_eq!(project.name.as_str(), "bi_analytics");
    }

    #[test]
    fn dbt_project_revision_lifecycle() {
        let rev_id = Uuid::new_v4();
        let proj_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let mut rev = DbtProjectRevision::new(
            rev_id,
            proj_id,
            1,
            "dbt/proj/rev/1",
            RevisionStatus::Draft,
            now,
            None,
            None,
        )
        .unwrap();

        assert_eq!(rev.revision_number, 1);
        assert!(rev.status.is_draft());

        let pub_time = Utc.with_ymd_and_hms(2026, 8, 28, 12, 30, 0).unwrap();
        rev.publish(pub_time).unwrap();
        assert!(rev.status.is_published());
        assert_eq!(rev.published_at, Some(pub_time));

        // Publishing again should error
        assert!(rev.publish(pub_time).is_err());
    }
}
