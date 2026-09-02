//! Query execution task domain model.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Lightweight task definition passed to execution workers and runners.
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
