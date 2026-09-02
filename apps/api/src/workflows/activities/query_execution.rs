use std::sync::Arc;
use serde::{Deserialize, Serialize};
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{
    application::query_execution_runner::QueryExecutionCommand,
    workflows::{
        activities::task_context::TemporalTaskContext, query_execution::QueryExecutionOutput,
    },
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum QueryExecutionActivityInput {
    Legacy(Uuid),
    Command(QueryExecutionCommand),
}

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    input: QueryExecutionActivityInput,
) -> Result<QueryExecutionOutput, ActivityError> {
    let output = match input {
        QueryExecutionActivityInput::Legacy(execution_id) => {
            activities
                .query_execution_runner_service
                .run(execution_id, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
        QueryExecutionActivityInput::Command(command) => {
            activities
                .query_execution_runner_service
                .run_command(command, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
    };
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
