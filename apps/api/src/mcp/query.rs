use std::{sync::Arc, time::Duration};

use rmcp::{model::CallToolResult, ErrorData as McpError};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::application::ports::query_execution::QueryExecutionRepository;

use super::{
    error::{invalid, mcp_error},
    types::ExecuteSqlInput,
    McpServer,
};

const POLL_INTERVAL: Duration = Duration::from_millis(250);
const SYNCHRONOUS_TIMEOUT: Duration = Duration::from_secs(55);

#[derive(Clone, Copy, Debug)]
pub(super) struct SubmittedQuery {
    pub(super) workspace_id: Uuid,
    pub(super) execution_id: Uuid,
}

#[derive(Debug, PartialEq)]
pub(super) enum QueryStatus {
    Completed(Option<Value>),
    Failed {
        status: String,
        error: Option<String>,
    },
    Pending(String),
}

pub(super) async fn submit(
    server: &McpServer,
    input: ExecuteSqlInput,
) -> Result<SubmittedQuery, McpError> {
    if input.sql.trim().is_empty() {
        return Err(invalid("SQL text cannot be empty"));
    }
    let service = crate::application::EnvironmentApplicationService::new(
        server.state.environment_repo.clone(),
    );
    let environment = service
        .find_environment(input.workspace_id, input.environment_id)
        .await
        .map_err(mcp_error)?
        .ok_or_else(|| invalid("Data environment not found"))?;
    let job = server
        .state
        .jobs
        .submit(input.workspace_id, &environment, input.sql, "EDITOR".into())
        .await
        .map_err(|e| match e {
            crate::infrastructure::postgres::execution::SubmitError::Database(error) => {
                mcp_error(error.to_string())
            }
        })?;
    let workflow_input = crate::workflows::query_execution::QueryExecutionInput {
        execution_id: job.id,
        workspace_id: input.workspace_id,
        environment_provider: environment.provider_type,
        environment_db_path: environment
            .config
            .get("db_path")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        sql_text: job.sql_text.clone(),
        purpose: job.purpose.clone(),
    };
    server
        .state
        .temporal
        .start_query_execution(workflow_input)
        .await
        .map_err(mcp_error)?;

    Ok(SubmittedQuery {
        workspace_id: input.workspace_id,
        execution_id: job.id,
    })
}

fn map_repository_result(
    result: Result<Option<(String, Option<Value>, Option<String>)>, String>,
) -> Result<QueryStatus, McpError> {
    match result {
        Ok(Some((status, result, _))) if status == "COMPLETED" => {
            Ok(QueryStatus::Completed(result))
        }
        Ok(Some((status, _, error))) if status == "FAILED" || status == "CANCELLED" => {
            Ok(QueryStatus::Failed { status, error })
        }
        Ok(Some((status, _, _))) => Ok(QueryStatus::Pending(status)),
        Ok(None) => Err(mcp_error("Query execution disappeared")),
        Err(error) => Err(mcp_error(error)),
    }
}

pub(super) async fn status(
    repo: &Arc<dyn QueryExecutionRepository>,
    query: SubmittedQuery,
) -> Result<QueryStatus, McpError> {
    map_repository_result(repo.result(query.workspace_id, query.execution_id).await)
}

pub(super) fn terminal_result(
    query: SubmittedQuery,
    status: &QueryStatus,
) -> Option<CallToolResult> {
    match status {
        QueryStatus::Completed(result) => Some(CallToolResult::structured(json!({
            "executionId": query.execution_id,
            "workspaceId": query.workspace_id,
            "result": result
        }))),
        QueryStatus::Failed { status, error } => Some(CallToolResult::structured_error(json!({
            "executionId": query.execution_id,
            "status": status,
            "error": error
        }))),
        QueryStatus::Pending(_) => None,
    }
}

pub(super) async fn wait_synchronously(
    repo: Arc<dyn QueryExecutionRepository>,
    query: SubmittedQuery,
) -> Result<CallToolResult, McpError> {
    let deadline = tokio::time::Instant::now() + SYNCHRONOUS_TIMEOUT;
    loop {
        let current = status(&repo, query).await?;
        if let Some(result) = terminal_result(query, &current) {
            return Ok(result);
        }
        let QueryStatus::Pending(current_status) = current else {
            unreachable!("terminal query statuses return above")
        };
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Ok(CallToolResult::structured(json!({
                "executionId": query.execution_id,
                "workspaceId": query.workspace_id,
                "status": current_status,
                "resourceUri": format!(
                    "learnsql://workspaces/{}/executions/{}",
                    query.workspace_id, query.execution_id
                ),
                "message": "The durable query execution is still running. Read the execution resource to check its status."
            })));
        }
        tokio::time::sleep(POLL_INTERVAL.min(deadline - now)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_completed_result() {
        assert_eq!(
            map_repository_result(Ok(Some((
                "COMPLETED".into(),
                Some(json!({"rows": [{"value": 1}]})),
                None
            ))))
            .unwrap(),
            QueryStatus::Completed(Some(json!({"rows": [{"value": 1}]})))
        );
    }

    #[test]
    fn maps_failed_and_cancelled_results() {
        for status in ["FAILED", "CANCELLED"] {
            assert_eq!(
                map_repository_result(Ok(Some((status.into(), None, Some("stopped".into())))))
                    .unwrap(),
                QueryStatus::Failed {
                    status: status.into(),
                    error: Some("stopped".into())
                }
            );
        }
    }

    #[test]
    fn maps_pending_status() {
        assert_eq!(
            map_repository_result(Ok(Some(("RUNNING".into(), None, None)))).unwrap(),
            QueryStatus::Pending("RUNNING".into())
        );
    }

    #[test]
    fn missing_execution_is_an_error() {
        assert!(map_repository_result(Ok(None)).is_err());
    }

    #[test]
    fn repository_failure_is_an_error() {
        assert!(map_repository_result(Err("repository error".to_string())).is_err());
    }
}
