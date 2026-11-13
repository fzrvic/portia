use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Lifecycle status for a dbt project revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RevisionStatus {
    Draft,
    Published,
}

impl RevisionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "DRAFT",
            Self::Published => "PUBLISHED",
        }
    }

    pub fn is_draft(&self) -> bool {
        matches!(self, Self::Draft)
    }

    pub fn is_published(&self) -> bool {
        matches!(self, Self::Published)
    }

    pub fn can_publish(&self) -> bool {
        matches!(self, Self::Draft)
    }
}

impl fmt::Display for RevisionStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for RevisionStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_uppercase().as_str() {
            "DRAFT" => Ok(Self::Draft),
            "PUBLISHED" => Ok(Self::Published),
            other => Err(format!("unknown dbt revision status: {other}")),
        }
    }
}

/// Lifecycle status for a dbt model materialization run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum MaterializationStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl MaterializationStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "QUEUED",
            Self::Running => "RUNNING",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
        }
    }

    /// Whether this materialization is currently occupying execution capacity.
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }

    /// Whether this materialization has reached a terminal state.
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    /// Checks if a transition from `self` to `target` is legally permitted by domain rules.
    pub fn can_transition_to(&self, target: Self) -> bool {
        match (self, target) {
            (Self::Queued, Self::Running | Self::Cancelled | Self::Failed) => true,
            (Self::Running, Self::Completed | Self::Failed | Self::Cancelled) => true,
            _ => false,
        }
    }
}

impl fmt::Display for MaterializationStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MaterializationStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_uppercase().as_str() {
            "QUEUED" => Ok(Self::Queued),
            "RUNNING" => Ok(Self::Running),
            "COMPLETED" => Ok(Self::Completed),
            "FAILED" => Ok(Self::Failed),
            "CANCELLED" => Ok(Self::Cancelled),
            other => Err(format!("unknown dbt materialization status: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::{MaterializationStatus, RevisionStatus};

    #[test]
    fn revision_status_parses_and_formats_correctly() {
        assert_eq!(
            RevisionStatus::from_str("DRAFT").unwrap(),
            RevisionStatus::Draft
        );
        assert_eq!(
            RevisionStatus::from_str("draft").unwrap(),
            RevisionStatus::Draft
        );
        assert_eq!(
            RevisionStatus::from_str("PUBLISHED").unwrap(),
            RevisionStatus::Published
        );
        assert_eq!(
            RevisionStatus::from_str("published").unwrap(),
            RevisionStatus::Published
        );
        assert!(RevisionStatus::from_str("UNKNOWN").is_err());

        assert_eq!(RevisionStatus::Draft.as_str(), "DRAFT");
        assert_eq!(RevisionStatus::Published.as_str(), "PUBLISHED");
        assert_eq!(RevisionStatus::Draft.to_string(), "DRAFT");
        assert_eq!(RevisionStatus::Published.to_string(), "PUBLISHED");

        assert!(RevisionStatus::Draft.is_draft());
        assert!(!RevisionStatus::Draft.is_published());
        assert!(RevisionStatus::Draft.can_publish());

        assert!(!RevisionStatus::Published.is_draft());
        assert!(RevisionStatus::Published.is_published());
        assert!(!RevisionStatus::Published.can_publish());
    }

    #[test]
    fn materialization_status_parses_and_checks_transitions() {
        assert_eq!(
            MaterializationStatus::from_str("QUEUED").unwrap(),
            MaterializationStatus::Queued
        );
        assert_eq!(
            MaterializationStatus::from_str("running").unwrap(),
            MaterializationStatus::Running
        );
        assert_eq!(
            MaterializationStatus::from_str("COMPLETED").unwrap(),
            MaterializationStatus::Completed
        );
        assert_eq!(
            MaterializationStatus::from_str("FAILED").unwrap(),
            MaterializationStatus::Failed
        );
        assert_eq!(
            MaterializationStatus::from_str("cancelled").unwrap(),
            MaterializationStatus::Cancelled
        );
        assert!(MaterializationStatus::from_str("invalid").is_err());

        assert!(MaterializationStatus::Queued.is_active());
        assert!(MaterializationStatus::Running.is_active());
        assert!(!MaterializationStatus::Completed.is_active());
        assert!(!MaterializationStatus::Failed.is_active());
        assert!(!MaterializationStatus::Cancelled.is_active());

        assert!(!MaterializationStatus::Queued.is_terminal());
        assert!(!MaterializationStatus::Running.is_terminal());
        assert!(MaterializationStatus::Completed.is_terminal());
        assert!(MaterializationStatus::Failed.is_terminal());
        assert!(MaterializationStatus::Cancelled.is_terminal());

        // Legal transitions
        assert!(MaterializationStatus::Queued.can_transition_to(MaterializationStatus::Running));
        assert!(MaterializationStatus::Queued.can_transition_to(MaterializationStatus::Cancelled));
        assert!(MaterializationStatus::Queued.can_transition_to(MaterializationStatus::Failed));
        assert!(MaterializationStatus::Running.can_transition_to(MaterializationStatus::Completed));
        assert!(MaterializationStatus::Running.can_transition_to(MaterializationStatus::Failed));
        assert!(MaterializationStatus::Running.can_transition_to(MaterializationStatus::Cancelled));

        // Illegal transitions
        assert!(!MaterializationStatus::Completed.can_transition_to(MaterializationStatus::Running));
        assert!(!MaterializationStatus::Failed.can_transition_to(MaterializationStatus::Running));
        assert!(!MaterializationStatus::Cancelled.can_transition_to(MaterializationStatus::Queued));
        assert!(!MaterializationStatus::Queued.can_transition_to(MaterializationStatus::Completed));
    }
}
