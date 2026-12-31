use std::time::Duration;

use rmcp::{
    model::{CallToolResult, CancelTaskParams, CreateTaskResult, GetTaskParams, GetTaskResult},
    task_manager::{TaskExit, TaskOptions},
    ErrorData as McpError,
};
use serde_json::Value;
use uuid::Uuid;

use super::{error::mcp_error, query, types::ExecuteSqlInput, McpServer};

pub(super) async fn start_query_task(
    server: &McpServer,
    input: ExecuteSqlInput,
) -> Result<CreateTaskResult, McpError> {
    let query = query::submit(server, input).await?;
    let repo = server.state.query_execution_repo.clone();
    let task = server.tasks.spawn(
        TaskOptions::new()
            .with_poll_interval_ms(500)
            .with_ttl_ms(3_600_000),
        move |ctx| {
            Box::pin(async move {
                loop {
                    tokio::select! {
                        _ = ctx.cancelled() => return Err(TaskExit::Cancelled),
                        _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                    }
                    let status = query::status(&repo, query).await.map_err(TaskExit::Error)?;
                    if let Some(result) = query::terminal_result(query, &status) {
                        return Ok(result);
                    }
                }
            })
        },
    );
    server.task_workflows.write().await.insert(
        task.task_id.clone(),
        (
            query.workspace_id,
            Some(query.execution_id),
            format!("query-execution-{}", query.execution_id),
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
                        "dbt-materialization" => {
                            let run = state
                                .dbt_materialization_repo
                                .find(workspace_id, job_id)
                                .await
                                .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?
                                .ok_or_else(|| {
                                    TaskExit::Error(mcp_error("dbt materialization run not found"))
                                })?;
                            serde_json::to_value(super::types::DbtMaterializationRunResult::from(
                                run,
                            ))
                        }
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
        (
            workspace_id,
            None,
            if kind == "dbt-materialization" {
                format!("dbt-materialization-{job_id}")
            } else {
                format!("{kind}-{job_id}")
            },
        ),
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
        if let Some(execution_id) = execution_id {
            server
                .state
                .query_jobs
                .cancel_and_signal(workspace_id, execution_id, &server.state.temporal)
                .await
                .map_err(|error| mcp_error(error.to_string()))?;
        } else {
            let _ = server.state.temporal.cancel_workflow(&workflow_id).await;
        }
        if let Some(run_id) = workflow_id
            .strip_prefix("dbt-materialization-")
            .and_then(|value| Uuid::parse_str(value).ok())
        {
            let _ = server
                .state
                .dbt_materialization_repo
                .cancel(run_id, "cancelled through MCP task")
                .await;
        }
    }
    server.tasks.cancel_task(&request.task_id)
}
