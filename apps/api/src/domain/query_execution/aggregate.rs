//! Query execution aggregate root entity.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::purpose::QueryPurpose;
use super::status::ExecutionStatus;

/// Validate SQL input text.
pub fn validate_sql(sql: &str) -> Result<String, String> {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return Err("SQL text cannot be empty".to_string());
    }
    Ok(trimmed.to_string())
}

/// Query execution aggregate root entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueryExecution {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Option<Uuid>,
    pub query_engine_id: Option<Uuid>,
    pub sql_text: String,
    pub purpose: String, // 'EDITOR', 'PREVIEW'
    pub status: String,  // 'QUEUED', 'RUNNING', 'COMPLETED', 'FAILED', 'CANCELLED'
    pub execution_time_ms: Option<f64>,
    pub row_count: Option<i32>,
    pub error_message: Option<String>,
    pub cancel_requested: bool,
    pub executed_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl QueryExecution {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        environment_id: Option<Uuid>,
        query_engine_id: Option<Uuid>,
        sql_text: &str,
        purpose: &str,
        status: &str,
        execution_time_ms: Option<f64>,
        row_count: Option<i32>,
        error_message: Option<String>,
        cancel_requested: bool,
        executed_at: DateTime<Utc>,
        started_at: Option<DateTime<Utc>>,
        completed_at: Option<DateTime<Utc>>,
    ) -> Result<Self, String> {
        if id.is_nil() {
            return Err("Execution ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        let valid_sql = validate_sql(sql_text)?;

        Ok(Self {
            id,
            workspace_id,
            environment_id,
            query_engine_id,
            sql_text: valid_sql,
            purpose: purpose.trim().to_uppercase(),
            status: status.trim().to_uppercase(),
            execution_time_ms,
            row_count,
            error_message,
            cancel_requested,
            executed_at,
            started_at,
            completed_at,
        })
    }

    pub fn execution_status(&self) -> Result<ExecutionStatus, String> {
        self.status.parse()
    }

    pub fn query_purpose(&self) -> Result<QueryPurpose, String> {
        self.purpose.parse()
    }

    pub fn is_terminal(&self) -> bool {
        self.execution_status().map(|s| s.is_terminal()).unwrap_or(false)
    }

    pub fn is_active(&self) -> bool {
        self.execution_status().map(|s| s.is_active()).unwrap_or(false)
    }

    pub fn can_cancel(&self) -> bool {
        !self.cancel_requested && self.is_active()
    }

    /// Requests cancellation of this query execution, transitioning state based on its current phase.
    pub fn request_cancellation(&mut self, now: DateTime<Utc>) -> CancellationOutcome {
        match self.execution_status() {
            Ok(ExecutionStatus::Queued) => {
                self.status = ExecutionStatus::Cancelled.to_string();
                self.cancel_requested = true;
                self.error_message = Some("Query cancelled before execution".to_string());
                self.completed_at = Some(now);
                CancellationOutcome::CancelledImmediate
            }
            Ok(ExecutionStatus::Running) => {
                self.cancel_requested = true;
                CancellationOutcome::CancelRequested
            }
            _ => CancellationOutcome::AlreadyTerminal,
        }
    }
}

/// The outcome of requesting cancellation on a query execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CancellationOutcome {
    /// The query was in a queued state and was immediately transitioned to CANCELLED.
    CancelledImmediate,
    /// The query is currently running, so cooperative cancellation was requested.
    CancelRequested,
    /// The query is already in a terminal state (COMPLETED, FAILED, CANCELLED).
    AlreadyTerminal,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_query_execution_aggregate_lifecycle() {
        let execution = QueryExecution::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(Uuid::new_v4()),
            None,
            "SELECT 42",
            "EDITOR",
            "QUEUED",
            None,
            None,
            None,
            false,
            Utc::now(),
            None,
            None,
        )
        .unwrap();

        assert!(execution.is_active());
        assert!(!execution.is_terminal());
        assert!(execution.can_cancel());
        assert_eq!(execution.execution_status().unwrap(), ExecutionStatus::Queued);
        assert_eq!(execution.query_purpose().unwrap(), QueryPurpose::Editor);
    }

    #[test]
    fn test_query_execution_cancellation_transitions() {
        let now = Utc::now();
        let mut queued_execution = QueryExecution::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(Uuid::new_v4()),
            None,
            "SELECT 1",
            "EDITOR",
            "QUEUED",
            None,
            None,
            None,
            false,
            now,
            None,
            None,
        )
        .unwrap();

        assert_eq!(
            queued_execution.request_cancellation(now),
            CancellationOutcome::CancelledImmediate
        );
        assert_eq!(queued_execution.status, "CANCELLED");
        assert!(queued_execution.cancel_requested);
        assert_eq!(
            queued_execution.error_message.as_deref(),
            Some("Query cancelled before execution")
        );
        assert_eq!(queued_execution.completed_at, Some(now));

        let mut running_execution = QueryExecution::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(Uuid::new_v4()),
            None,
            "SELECT 2",
            "EDITOR",
            "RUNNING",
            None,
            None,
            None,
            false,
            now,
            Some(now),
            None,
        )
        .unwrap();

        assert_eq!(
            running_execution.request_cancellation(now),
            CancellationOutcome::CancelRequested
        );
        assert_eq!(running_execution.status, "RUNNING");
        assert!(running_execution.cancel_requested);

        let mut completed_execution = QueryExecution::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some(Uuid::new_v4()),
            None,
            "SELECT 3",
            "EDITOR",
            "COMPLETED",
            Some(12.5),
            Some(10),
            None,
            false,
            now,
            Some(now),
            Some(now),
        )
        .unwrap();

        assert_eq!(
            completed_execution.request_cancellation(now),
            CancellationOutcome::AlreadyTerminal
        );
        assert_eq!(completed_execution.status, "COMPLETED");
        assert!(!completed_execution.cancel_requested);
    }
}
