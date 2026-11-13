//! TaskProjection aggregate root for tracking durable asynchronous workload state.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::task_identity::{DurableTaskId, DurableTaskKind};
use super::status::TaskStatus;

/// TaskProjection aggregate root managing cross-workload progress, errors, and terminal states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskProjection {
    pub kind: DurableTaskKind,
    pub task_id: Uuid,
    pub workspace_id: Uuid,
    pub status: TaskStatus,
    pub error_message: Option<String>,
    pub progress_bytes: Option<i64>,
    pub result_value: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl TaskProjection {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        kind: DurableTaskKind,
        task_id: Uuid,
        workspace_id: Uuid,
        status: TaskStatus,
        error_message: Option<String>,
        progress_bytes: Option<i64>,
        result_value: Option<serde_json::Value>,
        created_at: DateTime<Utc>,
        started_at: Option<DateTime<Utc>>,
        completed_at: Option<DateTime<Utc>>,
    ) -> Result<Self, String> {
        if task_id.is_nil() {
            return Err("Task ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        Ok(Self {
            kind,
            task_id,
            workspace_id,
            status,
            error_message,
            progress_bytes,
            result_value,
            created_at,
            started_at,
            completed_at,
        })
    }

    pub fn identity(&self) -> DurableTaskId {
        DurableTaskId::new(self.kind, self.workspace_id, self.task_id)
    }

    pub fn start(&mut self, started_at: DateTime<Utc>) -> Result<(), String> {
        if !self.status.can_transition_to(TaskStatus::Running) {
            return Err(format!("Cannot start task in status {}", self.status));
        }
        self.status = TaskStatus::Running;
        self.started_at = Some(started_at);
        Ok(())
    }

    pub fn update_progress(&mut self, bytes: i64) -> Result<(), String> {
        if self.status.is_terminal() {
            return Err("Cannot update progress of a terminal task".to_string());
        }
        self.progress_bytes = Some(bytes);
        Ok(())
    }

    pub fn complete(
        &mut self,
        result: Option<serde_json::Value>,
        completed_at: DateTime<Utc>,
    ) -> Result<(), String> {
        if !self.status.can_transition_to(TaskStatus::Completed) {
            return Err(format!("Cannot complete task in status {}", self.status));
        }
        self.status = TaskStatus::Completed;
        self.result_value = result;
        self.completed_at = Some(completed_at);
        Ok(())
    }

    pub fn fail(&mut self, error: impl Into<String>, completed_at: DateTime<Utc>) -> Result<(), String> {
        if !self.status.can_transition_to(TaskStatus::Failed) {
            return Err(format!("Cannot fail task in status {}", self.status));
        }
        self.status = TaskStatus::Failed;
        self.error_message = Some(error.into());
        self.completed_at = Some(completed_at);
        Ok(())
    }

    pub fn cancel(&mut self, reason: impl Into<String>, completed_at: DateTime<Utc>) -> Result<(), String> {
        if !self.status.can_transition_to(TaskStatus::Cancelled) {
            return Err(format!("Cannot cancel task in status {}", self.status));
        }
        self.status = TaskStatus::Cancelled;
        self.error_message = Some(reason.into());
        self.completed_at = Some(completed_at);
        Ok(())
    }
}

/// Transitional alias for compatibility with application ports.
pub type TaskProjectionRecord = TaskProjection;

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_task_projection_lifecycle_transitions() {
        let task_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let mut projection = TaskProjection::new(
            DurableTaskKind::LakeIngestion,
            task_id,
            ws_id,
            TaskStatus::Queued,
            None,
            None,
            None,
            now,
            None,
            None,
        )
        .unwrap();

        assert_eq!(projection.identity().workflow_id(), format!("lake-import-{task_id}"));
        assert_eq!(projection.status, TaskStatus::Queued);

        // Update progress while queued
        assert!(projection.update_progress(1024).is_ok());
        assert_eq!(projection.progress_bytes, Some(1024));

        // Start
        let start_time = Utc.with_ymd_and_hms(2026, 8, 28, 12, 1, 0).unwrap();
        assert!(projection.start(start_time).is_ok());
        assert_eq!(projection.status, TaskStatus::Running);
        assert_eq!(projection.started_at, Some(start_time));

        // Complete
        let complete_time = Utc.with_ymd_and_hms(2026, 8, 28, 12, 2, 0).unwrap();
        let result = serde_json::json!({"imported_rows": 500});
        assert!(projection.complete(Some(result.clone()), complete_time).is_ok());
        assert_eq!(projection.status, TaskStatus::Completed);
        assert_eq!(projection.result_value, Some(result));
        assert_eq!(projection.completed_at, Some(complete_time));

        // Attempting to fail or update progress after completion should error
        assert!(projection.fail("fail", complete_time).is_err());
        assert!(projection.update_progress(2048).is_err());
    }

    #[test]
    fn test_task_projection_nil_id_rejections() {
        let now = Utc::now();
        assert!(TaskProjection::new(
            DurableTaskKind::QueryExecution,
            Uuid::nil(),
            Uuid::new_v4(),
            TaskStatus::Queued,
            None,
            None,
            None,
            now,
            None,
            None,
        )
        .is_err());

        assert!(TaskProjection::new(
            DurableTaskKind::QueryExecution,
            Uuid::new_v4(),
            Uuid::nil(),
            TaskStatus::Queued,
            None,
            None,
            None,
            now,
            None,
            None,
        )
        .is_err());
    }
}
