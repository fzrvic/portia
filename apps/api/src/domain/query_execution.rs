//! Query execution domain models, status state machine, and value objects.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Status of a query execution job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ExecutionStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl ExecutionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "QUEUED",
            Self::Running => "RUNNING",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
        }
    }

    /// Whether this status is terminal (cannot transition further).
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    /// Whether this execution is actively running or scheduled.
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }

    /// Whether this execution can be cancelled by the user.
    pub fn can_cancel(&self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }

    /// Validates if transition to `target` status is allowed by domain rules.
    pub fn can_transition_to(&self, target: Self) -> bool {
        match self {
            Self::Queued => true, // Can move to Running, Completed, Failed, Cancelled
            Self::Running => matches!(
                target,
                Self::Running | Self::Completed | Self::Failed | Self::Cancelled
            ),
            Self::Completed | Self::Failed | Self::Cancelled => false, // Terminal
        }
    }
}

impl fmt::Display for ExecutionStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for ExecutionStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "QUEUED" => Ok(Self::Queued),
            "RUNNING" => Ok(Self::Running),
            "COMPLETED" => Ok(Self::Completed),
            "FAILED" => Ok(Self::Failed),
            "CANCELLED" | "CANCELED" => Ok(Self::Cancelled),
            other => Err(format!("Unknown execution status: '{other}'")),
        }
    }
}

/// Purpose of query execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum QueryPurpose {
    Editor,
    Preview,
}

impl QueryPurpose {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Editor => "EDITOR",
            Self::Preview => "PREVIEW",
        }
    }

    pub fn default_limit(&self) -> Option<usize> {
        match self {
            Self::Editor => None,
            Self::Preview => Some(1000),
        }
    }
}

impl fmt::Display for QueryPurpose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for QueryPurpose {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "EDITOR" => Ok(Self::Editor),
            "PREVIEW" => Ok(Self::Preview),
            other => Err(format!("Unknown query purpose: '{other}'")),
        }
    }
}

/// Validate SQL text input.
pub fn validate_sql(sql: &str) -> Result<String, String> {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return Err("SQL statement cannot be empty".to_string());
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_status_state_machine_transitions() {
        assert!(ExecutionStatus::Queued.can_transition_to(ExecutionStatus::Running));
        assert!(ExecutionStatus::Running.can_transition_to(ExecutionStatus::Completed));
        assert!(ExecutionStatus::Running.can_transition_to(ExecutionStatus::Failed));
        assert!(ExecutionStatus::Running.can_transition_to(ExecutionStatus::Cancelled));

        assert!(!ExecutionStatus::Completed.can_transition_to(ExecutionStatus::Running));
        assert!(!ExecutionStatus::Failed.can_transition_to(ExecutionStatus::Running));
        assert!(!ExecutionStatus::Cancelled.can_transition_to(ExecutionStatus::Queued));

        assert!(ExecutionStatus::Completed.is_terminal());
        assert!(ExecutionStatus::Failed.is_terminal());
        assert!(ExecutionStatus::Cancelled.is_terminal());
        assert!(!ExecutionStatus::Queued.is_terminal());
        assert!(!ExecutionStatus::Running.is_terminal());
    }

    #[test]
    fn status_and_purpose_parsing() {
        assert_eq!(
            "RUNNING".parse::<ExecutionStatus>().unwrap(),
            ExecutionStatus::Running
        );
        assert_eq!(
            "cancelled".parse::<ExecutionStatus>().unwrap(),
            ExecutionStatus::Cancelled
        );
        assert_eq!(
            "PREVIEW".parse::<QueryPurpose>().unwrap(),
            QueryPurpose::Preview
        );
        assert_eq!(
            "editor".parse::<QueryPurpose>().unwrap(),
            QueryPurpose::Editor
        );
    }

    #[test]
    fn sql_validation() {
        assert!(validate_sql("").is_err());
        assert!(validate_sql("   ").is_err());
        assert_eq!(validate_sql(" SELECT 1 ").unwrap(), "SELECT 1");
    }
}
