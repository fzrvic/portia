//! Application port for unified task projection queries and guarded lifecycle transitions.

pub use crate::shared::temporal::{
    projection::{TaskProjection, TaskProjectionRecord},
    status::{TaskProjectionStatus, TaskStatus},
    task_identity::{DurableTaskId, DurableTaskKind},
};

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait TaskProjectionRepository: Send + Sync {
    async fn find_projection(
        &self,
        identity: DurableTaskId,
    ) -> Result<Option<TaskProjection>, String>;

    async fn transition_guarded(
        &self,
        identity: DurableTaskId,
        expected_current_status: &[TaskStatus],
        new_status: TaskStatus,
        error_message: Option<&str>,
    ) -> Result<bool, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_projection_status_properties() {
        assert_eq!(TaskStatus::Queued.as_str(), "QUEUED");
        assert_eq!(TaskStatus::Running.to_string(), "RUNNING");
        assert!(!TaskStatus::Queued.is_terminal());
        assert!(!TaskStatus::Running.is_terminal());
        assert!(TaskStatus::Completed.is_terminal());
        assert!(TaskStatus::Failed.is_terminal());
        assert!(TaskStatus::Cancelled.is_terminal());
    }
}
