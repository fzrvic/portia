use super::{activities::JobActivities, job_activity_options};
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceLakeRefreshInput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub event_ids: Vec<Uuid>,
}
#[workflow]
#[derive(Default)]
pub struct WorkspaceLakeRefreshWorkflow;
#[workflow_methods]
impl WorkspaceLakeRefreshWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: WorkspaceLakeRefreshInput,
    ) -> WorkflowResult<()> {
        ctx.start_activity(
            JobActivities::run_workspace_lake_refresh,
            input,
            job_activity_options(15, 3),
        )
        .await?;
        Ok(())
    }
}
