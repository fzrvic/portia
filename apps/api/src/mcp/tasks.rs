use std::time::Duration;

use rmcp::{
    model::{CallToolResult, CancelTaskParams, CreateTaskResult, GetTaskParams, GetTaskResult},
    task_manager::{TaskExit, TaskOptions},
    ErrorData as McpError,
};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    error::{invalid, mcp_error},
    types::ExecuteSqlInput,
    McpServer,
};

pub(super) async fn start_query_task(
    server: &McpServer,
    input: ExecuteSqlInput,
) -> Result<CreateTaskResult, McpError> {
    if input.sql.trim().is_empty() {
        return Err(invalid("SQL text cannot be empty"));
    }
    let environment = server
        .state
        .environment_repo
        .find(input.workspace_id, input.environment_id)
        .await
        .map_err(|e| mcp_error(e.to_string()))?
        .ok_or_else(|| invalid("Data environment not found"))?;
    let job = server
        .state
        .jobs
        .submit(input.workspace_id, &environment, input.sql, "EDITOR".into())
        .await
        .map_err(|e| match e {
            crate::services::execution::SubmitError::Database(error) => {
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

    let repo = server.state.query_execution_repo.clone();
    let workspace_id = input.workspace_id;
    let execution_id = job.id;
    let task = server.tasks.spawn(
        TaskOptions::new().with_poll_interval_ms(500).with_ttl_ms(3_600_000),
        move |ctx| Box::pin(async move {
            loop {
                tokio::select! {
                    _ = ctx.cancelled() => return Err(TaskExit::Cancelled),
                    _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                }
                match repo.result(workspace_id, execution_id).await {
                    Ok(Some((status, result, _error))) if status == "COMPLETED" => {
                        return Ok(CallToolResult::structured(json!({
                            "executionId": execution_id, "workspaceId": workspace_id, "result": result
                        })));
                    }
                    Ok(Some((status, _, error))) if status == "FAILED" || status == "CANCELLED" => {
                        return Ok(CallToolResult::structured_error(json!({
                            "executionId": execution_id, "status": status, "error": error
                        })));
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => return Err(TaskExit::Error(mcp_error("Query execution disappeared"))),
                    Err(error) => return Err(TaskExit::Error(mcp_error(error.to_string()))),
                }
            }
        }),
    );
    server.task_workflows.write().await.insert(
        task.task_id.clone(),
        (
            workspace_id,
            Some(execution_id),
            format!("query-execution-{execution_id}"),
        ),
    );
    Ok(CreateTaskResult::new(task))
}

pub(super) async fn start_backend_task(
    server: &McpServer,
    kind: &'static str,
    workspace_id: Uuid,
    job_id: Uuid,
) -> Result<CreateTaskResult, McpError> {
    let state = server.state.clone();
    let task = server.tasks.spawn(
        TaskOptions::new()
            .with_poll_interval_ms(500)
            .with_ttl_ms(7_200_000),
        move |ctx| {
            Box::pin(async move {
                loop {
                    tokio::select! {
                        _ = ctx.cancelled() => return Err(TaskExit::Cancelled),
                        _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                    }
                    let value = match kind {
                        "kaggle" => serde_json::to_value(
                            state
                                .raw_job_repo
                                .get_kaggle_import_job(workspace_id, job_id)
                                .await
                                .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?
                                .ok_or_else(|| {
                                    TaskExit::Error(mcp_error("Kaggle job not found"))
                                })?,
                        ),
                        "google-drive" => serde_json::to_value(
                            state
                                .google_drive_job_repo
                                .get_google_drive_import_job(workspace_id, job_id)
                                .await
                                .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?
                                .ok_or_else(|| {
                                    TaskExit::Error(mcp_error("Google Drive job not found"))
                                })?,
                        ),
                        "lake-import" => serde_json::to_value(
                            state
                                .lake_job_repo
                                .get_lake_import_job(workspace_id, job_id)
                                .await
                                .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?
                                .ok_or_else(|| {
                                    TaskExit::Error(mcp_error("Lake import job not found"))
                                })?,
                        ),
                        "dataset" => serde_json::to_value(
                            state
                                .dataset_job_repo
                                .get_dataset_reconciliation_job(workspace_id, job_id)
                                .await
                                .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?
                                .ok_or_else(|| {
                                    TaskExit::Error(mcp_error("Dataset job not found"))
                                })?,
                        ),
                        _ => return Err(TaskExit::Error(mcp_error("Unknown backend job kind"))),
                    }
                    .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?;
                    match value
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("FAILED")
                    {
                        "COMPLETED" => return Ok(CallToolResult::structured(value)),
                        "FAILED" | "CANCELLED" => {
                            return Ok(CallToolResult::structured_error(value))
                        }
                        _ => {}
                    }
                }
            })
        },
    );
    server.task_workflows.write().await.insert(
        task.task_id.clone(),
        (workspace_id, None, format!("{kind}-{job_id}")),
    );
    Ok(CreateTaskResult::new(task))
}

pub(super) fn get_task(
    server: &McpServer,
    request: &GetTaskParams,
) -> Result<GetTaskResult, McpError> {
    Ok(GetTaskResult::new(server.tasks.get_task(&request.task_id)?))
}

pub(super) async fn cancel_task(
    server: &McpServer,
    request: &CancelTaskParams,
) -> Result<(), McpError> {
    if let Some((workspace_id, execution_id, workflow_id)) = server
        .task_workflows
        .read()
        .await
        .get(&request.task_id)
        .cloned()
    {
        let _ = server.state.temporal.cancel_workflow(&workflow_id).await;
        if let Some(execution_id) = execution_id {
            let _ = server.state.jobs.cancel(workspace_id, execution_id).await;
        }
    }
    server.tasks.cancel_task(&request.task_id)
}
