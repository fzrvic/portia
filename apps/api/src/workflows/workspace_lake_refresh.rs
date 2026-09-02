use super::{
    activities::{JobActivities, WorkspaceLakeRefreshActivityInput},
    job_activity_options,
};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};

pub use crate::application::ports::workspace_lake_refresh::WorkspaceLakeRefreshInput;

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
            WorkspaceLakeRefreshActivityInput::Legacy(input),
            job_activity_options(15, 3),
        )
        .await?;
        Ok(())
    }
}
