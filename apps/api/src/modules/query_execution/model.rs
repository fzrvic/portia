//! Query execution models, status transitions, and output types.

use std::{fmt, str::FromStr};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

pub fn validate_sql(sql: &str) -> Result<String, String> {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return Err("SQL text cannot be empty".to_string());
    }
    Ok(trimmed.to_string())
}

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

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }

    pub fn can_cancel(&self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }

    pub fn can_transition_to(&self, target: Self) -> bool {
        match self {
            Self::Queued => true,
            Self::Running => matches!(
                target,
                Self::Running | Self::Completed | Self::Failed | Self::Cancelled
            ),
            Self::Completed | Self::Failed | Self::Cancelled => false,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryExecutionTask {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_provider: Option<String>,
    pub environment_db_path: Option<String>,
    pub sql_text: String,
    pub status: String,
    pub cancel_requested: bool,
}

impl QueryExecutionTask {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        environment_provider: Option<String>,
        environment_db_path: Option<String>,
        sql_text: &str,
        status: &str,
        cancel_requested: bool,
    ) -> Result<Self, String> {
        if id.is_nil() {
            return Err("Task ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        let trimmed_sql = sql_text.trim();
        if trimmed_sql.is_empty() {
            return Err("SQL text cannot be empty".to_string());
        }

        Ok(Self {
            id,
            workspace_id,
            environment_provider,
            environment_db_path,
            sql_text: trimmed_sql.to_string(),
            status: status.trim().to_uppercase(),
            cancel_requested,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CancellationOutcome {
    CancelledImmediate,
    CancelRequested,
    AlreadyTerminal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow)]
pub struct QueryExecution {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Option<Uuid>,
    pub query_engine_id: Option<Uuid>,
    pub sql_text: String,
    pub purpose: String,
    pub status: String,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryOutput {
    pub columns: Vec<String>,
    pub rows: Vec<serde_json::Value>,
    pub execution_time_ms: f64,
    pub row_count: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueryEngineError {
    pub message: String,
    pub execution_time_ms: f64,
}

impl QueryEngineError {
    pub fn new(message: impl Into<String>, execution_time_ms: f64) -> Self {
        Self {
            message: message.into(),
            execution_time_ms,
        }
    }
}

impl std::fmt::Display for QueryEngineError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_status_parsing_and_properties() {
        assert_eq!(
            "QUEUED".parse::<ExecutionStatus>().unwrap(),
            ExecutionStatus::Queued
        );
        assert_eq!(
            "running".parse::<ExecutionStatus>().unwrap(),
            ExecutionStatus::Running
        );
        assert_eq!(
            "CANCELED".parse::<ExecutionStatus>().unwrap(),
            ExecutionStatus::Cancelled
        );
        assert!("INVALID".parse::<ExecutionStatus>().is_err());

        assert!(ExecutionStatus::Queued.is_active());
        assert!(ExecutionStatus::Running.is_active());
        assert!(!ExecutionStatus::Completed.is_active());

        assert!(ExecutionStatus::Completed.is_terminal());
        assert!(ExecutionStatus::Failed.is_terminal());
        assert!(ExecutionStatus::Cancelled.is_terminal());
        assert!(!ExecutionStatus::Queued.is_terminal());
        assert!(!ExecutionStatus::Running.is_terminal());
    }

    #[test]
    fn execution_status_transition_rules() {
        assert!(ExecutionStatus::Queued.can_transition_to(ExecutionStatus::Running));
        assert!(ExecutionStatus::Queued.can_transition_to(ExecutionStatus::Cancelled));
        assert!(ExecutionStatus::Running.can_transition_to(ExecutionStatus::Completed));
        assert!(ExecutionStatus::Running.can_transition_to(ExecutionStatus::Failed));
        assert!(!ExecutionStatus::Completed.can_transition_to(ExecutionStatus::Running));
        assert!(!ExecutionStatus::Failed.can_transition_to(ExecutionStatus::Queued));
    }

    #[test]
    fn query_purpose_properties() {
        assert_eq!(
            "EDITOR".parse::<QueryPurpose>().unwrap(),
            QueryPurpose::Editor
        );
        assert_eq!(
            "preview".parse::<QueryPurpose>().unwrap(),
            QueryPurpose::Preview
        );
        assert_eq!(QueryPurpose::Editor.default_limit(), None);
        assert_eq!(QueryPurpose::Preview.default_limit(), Some(1000));
    }

    #[test]
    fn test_query_execution_task_creation() {
        let task = QueryExecutionTask::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Some("DUCKDB".to_string()),
            Some("/tmp/test.duckdb".to_string()),
            "SELECT 1",
            "QUEUED",
            false,
        )
        .unwrap();

        assert_eq!(task.environment_provider, Some("DUCKDB".to_string()));
        assert_eq!(task.status, "QUEUED");
        assert!(!task.cancel_requested);

        assert!(QueryExecutionTask::new(
            Uuid::nil(),
            Uuid::new_v4(),
            None,
            None,
            "SELECT 1",
            "QUEUED",
            false,
        )
        .is_err());
    }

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
