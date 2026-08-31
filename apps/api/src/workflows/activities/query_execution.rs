use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{
    application::ports::query_execution::{QueryCancellation, QueryOutput},
    workflows::query_execution::QueryExecutionOutput,
};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    execution_id: Uuid,
) -> Result<QueryExecutionOutput, ActivityError> {
    let _permit = activities
        .query_slots
        .acquire()
        .await
        .map_err(activity_error)?;
    match run_inner(&activities, ctx, execution_id).await {
        Ok(output) => Ok(output),
        Err(error) => {
            let _ = activities
                .query_execution_repo
                .fail_execution(execution_id, &error)
                .await;
            Err(activity_error(error))
        }
    }
}

async fn run_inner(
    activities: &JobActivities,
    ctx: ActivityContext,
    execution_id: Uuid,
) -> Result<QueryExecutionOutput, String> {
    let input = activities
        .query_execution_repo
        .find_task(execution_id)
        .await?
        .ok_or_else(|| "Query execution not found".to_string())?;

    if input.status == "COMPLETED" {
        let value = activities
            .query_execution_repo
            .get_result_value(execution_id)
            .await?
            .ok_or_else(|| "Completed query result value not found".to_string())?;
        let result: QueryOutput = serde_json::from_value(value).map_err(|e| e.to_string())?;
        return Ok(query_output(execution_id, result));
    }
    if input.cancel_requested || ctx.is_cancelled() {
        return Err("Query cancelled".to_string());
    }
    activities
        .query_execution_repo
        .start_execution(execution_id)
        .await?;

    struct ActivityCancellation(ActivityContext);
    #[async_trait::async_trait]
    impl QueryCancellation for ActivityCancellation {
        async fn cancelled(self: Box<Self>) {
            self.0.cancelled().await;
        }
    }

    let result = activities
        .query_engine_executor
        .execute_query(
            input
                .environment_provider
                .as_deref()
                .ok_or_else(|| "Query provider is not configured".to_string())?,
            input
                .environment_db_path
                .as_deref()
                .ok_or_else(|| "Query database path is not configured".to_string())?,
            &input.sql_text,
            Some(Box::new(ActivityCancellation(ctx.clone()))),
        )
        .await;

    if ctx.is_cancelled() {
        activities
            .query_execution_repo
            .cancel_execution(execution_id)
            .await?;
        return Err("Query cancelled".to_string());
    }
    let (status, result, error) = match result {
        Ok(result) => ("COMPLETED", Some(result), None),
        Err(error) => ("FAILED", None, Some(error)),
    };
    let result_json = result
        .as_ref()
        .map(|result| serde_json::to_value(result).map_err(|e| e.to_string()))
        .transpose()?;

    activities
        .query_execution_repo
        .complete_execution(
            execution_id,
            status,
            result_json,
            error.as_ref().map(|error| error.message.as_str()),
        )
        .await?;
    let _ = activities
        .query_execution_repo
        .prune_historical(input.workspace_id)
        .await;
    Ok(match result {
        Some(result) => query_output(execution_id, result),
        None => QueryExecutionOutput {
            execution_id,
            columns: vec![],
            rows: vec![],
            row_count: 0,
            execution_time_ms: error.as_ref().map_or(0.0, |error| error.execution_time_ms),
            truncated: false,
            error: error.map(|error| error.message),
        },
    })
}

fn query_output(execution_id: Uuid, result: QueryOutput) -> QueryExecutionOutput {
    QueryExecutionOutput {
        execution_id,
        columns: result.columns,
        rows: result.rows,
        row_count: result.row_count,
        execution_time_ms: result.execution_time_ms,
        truncated: result.truncated,
        error: None,
    }
}
