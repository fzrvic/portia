use super::{activities::JobActivities, job_activity_options};
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryExecutionInput {
    pub execution_id: Uuid,
    pub workspace_id: Uuid,
    pub environment_provider: String,
    pub environment_db_path: String,
    pub sql_text: String,
    pub purpose: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryExecutionOutput {
    pub execution_id: Uuid,
    pub columns: Vec<String>,
    pub rows: Vec<serde_json::Value>,
    pub row_count: usize,
    pub execution_time_ms: f64,
    pub truncated: bool,
    pub error: Option<String>,
}

#[workflow]
#[derive(Default)]
pub struct QueryExecutionWorkflow;

#[workflow_methods]
impl QueryExecutionWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: QueryExecutionInput,
    ) -> WorkflowResult<QueryExecutionOutput> {
        Ok(ctx
            .start_activity(
                JobActivities::run_query_execution,
                input.execution_id,
                job_activity_options(10, 2),
            )
            .await?)
    }
}
