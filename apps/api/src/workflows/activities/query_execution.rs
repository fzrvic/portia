use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::workflows::{
    activities::task_context::TemporalTaskContext, query_execution::QueryExecutionOutput,
};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    execution_id: Uuid,
) -> Result<QueryExecutionOutput, ActivityError> {
    let output = activities
        .query_execution_runner_service
        .run(execution_id, &TemporalTaskContext::new(ctx))
        .await
        .map_err(activity_error)?;
    Ok(QueryExecutionOutput {
        execution_id: output.execution_id,
        columns: output.columns,
        rows: output.rows,
        row_count: output.row_count,
        execution_time_ms: output.execution_time_ms,
        truncated: output.truncated,
        error: output.error,
    })
}
