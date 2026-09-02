//! Task and dispatch lifecycle state machine models.

use std::{fmt, str::FromStr};
use serde::{Deserialize, Serialize};

/// Lifecycle execution status of a task projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TaskStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "QUEUED",
            Self::Running => "RUNNING",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    pub fn can_transition_to(&self, target: TaskStatus) -> bool {
        if self.is_terminal() {
            return false;
        }
        match (self, target) {
            (Self::Queued, Self::Running | Self::Failed | Self::Cancelled) => true,
            (Self::Running, Self::Completed | Self::Failed | Self::Cancelled) => true,
            _ => false,
        }
    }
}

impl fmt::Display for TaskStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for TaskStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "QUEUED" => Ok(Self::Queued),
            "RUNNING" => Ok(Self::Running),
            "COMPLETED" => Ok(Self::Completed),
            "FAILED" => Ok(Self::Failed),
            "CANCELLED" => Ok(Self::Cancelled),
            other => Err(format!("Unknown task status: '{other}'")),
        }
    }
}

/// Transitional alias for compatibility with task projection queries.
pub type TaskProjectionStatus = TaskStatus;

/// Status of transactional workflow dispatch outbox item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DispatchStatus {
    Pending,
    Leased,
    Acknowledged,
    Failed,
}

impl DispatchStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Leased => "LEASED",
            Self::Acknowledged => "ACKNOWLEDGED",
            Self::Failed => "FAILED",
        }
    }

    pub fn can_lease(&self) -> bool {
        matches!(self, Self::Pending | Self::Leased)
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Acknowledged | Self::Failed)
    }
}

impl fmt::Display for DispatchStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for DispatchStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "PENDING" => Ok(Self::Pending),
            "LEASED" => Ok(Self::Leased),
            "ACKNOWLEDGED" => Ok(Self::Acknowledged),
            "FAILED" => Ok(Self::Failed),
            other => Err(format!("Unknown dispatch status: '{other}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_status_properties_and_transitions() {
        assert_eq!(TaskStatus::Queued.as_str(), "QUEUED");
        assert_eq!(TaskStatus::Running.to_string(), "RUNNING");
        assert!(TaskStatus::Queued.is_active());
        assert!(TaskStatus::Running.is_active());
        assert!(!TaskStatus::Completed.is_active());
        assert!(!TaskStatus::Failed.is_active());
        assert!(!TaskStatus::Cancelled.is_active());

        assert!(!TaskStatus::Queued.is_terminal());
        assert!(!TaskStatus::Running.is_terminal());
        assert!(TaskStatus::Completed.is_terminal());
        assert!(TaskStatus::Failed.is_terminal());
        assert!(TaskStatus::Cancelled.is_terminal());

        // Valid transitions
        assert!(TaskStatus::Queued.can_transition_to(TaskStatus::Running));
        assert!(TaskStatus::Queued.can_transition_to(TaskStatus::Failed));
        assert!(TaskStatus::Queued.can_transition_to(TaskStatus::Cancelled));
        assert!(TaskStatus::Running.can_transition_to(TaskStatus::Completed));
        assert!(TaskStatus::Running.can_transition_to(TaskStatus::Failed));
        assert!(TaskStatus::Running.can_transition_to(TaskStatus::Cancelled));

        // Invalid transitions
        assert!(!TaskStatus::Queued.can_transition_to(TaskStatus::Completed));
        assert!(!TaskStatus::Completed.can_transition_to(TaskStatus::Running));
        assert!(!TaskStatus::Failed.can_transition_to(TaskStatus::Running));
        assert!(!TaskStatus::Cancelled.can_transition_to(TaskStatus::Running));

        assert_eq!("QUEUED".parse::<TaskStatus>().unwrap(), TaskStatus::Queued);
        assert_eq!("RUNNING".parse::<TaskStatus>().unwrap(), TaskStatus::Running);
        assert_eq!("COMPLETED".parse::<TaskStatus>().unwrap(), TaskStatus::Completed);
        assert_eq!("FAILED".parse::<TaskStatus>().unwrap(), TaskStatus::Failed);
        assert_eq!("CANCELLED".parse::<TaskStatus>().unwrap(), TaskStatus::Cancelled);
        assert!("UNKNOWN".parse::<TaskStatus>().is_err());
    }

    #[test]
    fn test_dispatch_status_properties_and_parsing() {
        assert_eq!(DispatchStatus::Pending.as_str(), "PENDING");
        assert_eq!(DispatchStatus::Leased.to_string(), "LEASED");
        assert!(DispatchStatus::Pending.can_lease());
        assert!(DispatchStatus::Leased.can_lease());
        assert!(!DispatchStatus::Acknowledged.can_lease());
        assert!(!DispatchStatus::Failed.can_lease());

        assert!(!DispatchStatus::Pending.is_terminal());
        assert!(!DispatchStatus::Leased.is_terminal());
        assert!(DispatchStatus::Acknowledged.is_terminal());
        assert!(DispatchStatus::Failed.is_terminal());

        assert_eq!("PENDING".parse::<DispatchStatus>().unwrap(), DispatchStatus::Pending);
        assert_eq!("LEASED".parse::<DispatchStatus>().unwrap(), DispatchStatus::Leased);
        assert_eq!("ACKNOWLEDGED".parse::<DispatchStatus>().unwrap(), DispatchStatus::Acknowledged);
        assert_eq!("FAILED".parse::<DispatchStatus>().unwrap(), DispatchStatus::Failed);
        assert!("INVALID".parse::<DispatchStatus>().is_err());
    }
}
