//! Application port for unified task projection queries and guarded lifecycle transitions.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::application::durable_tasks::{DurableTaskId, DurableTaskKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TaskProjectionStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl TaskProjectionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "QUEUED",
            Self::Running => "RUNNING",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

impl std::fmt::Display for TaskProjectionStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskProjectionRecord {
    pub kind: DurableTaskKind,
    pub task_id: Uuid,
    pub workspace_id: Uuid,
    pub status: TaskProjectionStatus,
    pub error_message: Option<String>,
    pub progress_bytes: Option<i64>,
    pub result_value: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait TaskProjectionRepository: Send + Sync {
    async fn find_projection(
        &self,
        identity: DurableTaskId,
    ) -> Result<Option<TaskProjectionRecord>, String>;

    async fn transition_guarded(
        &self,
        identity: DurableTaskId,
        expected_current_status: &[TaskProjectionStatus],
        new_status: TaskProjectionStatus,
        error_message: Option<&str>,
    ) -> Result<bool, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_projection_status_properties() {
        assert_eq!(TaskProjectionStatus::Queued.as_str(), "QUEUED");
        assert_eq!(TaskProjectionStatus::Running.to_string(), "RUNNING");
        assert!(!TaskProjectionStatus::Queued.is_terminal());
        assert!(!TaskProjectionStatus::Running.is_terminal());
        assert!(TaskProjectionStatus::Completed.is_terminal());
        assert!(TaskProjectionStatus::Failed.is_terminal());
        assert!(TaskProjectionStatus::Cancelled.is_terminal());
    }
}
