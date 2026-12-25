use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};

use super::{activities::JobActivities, job_activity_options};
use crate::raw_assets::url::model::UrlImportIdentity;

#[workflow]
#[derive(Default)]
pub struct UrlImportWorkflow;

#[workflow_methods]
impl UrlImportWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: UrlImportIdentity,
    ) -> WorkflowResult<()> {
        let outcome = ctx
            .start_activity(
                JobActivities::run_url_import,
                input,
                job_activity_options(15, 3),
            )
            .await;
        if outcome.is_err() {
            ctx.start_activity(
                JobActivities::finalize_failed_url_import,
                input,
                job_activity_options(15, 3),
            )
            .await?;
        }
        outcome?;
        Ok(())
    }
}
