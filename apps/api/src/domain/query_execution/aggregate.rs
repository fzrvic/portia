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
}
