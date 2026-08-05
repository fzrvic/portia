use super::{activities::JobActivities, job_activity_options};
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeIngestionInput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeIngestionOutput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub created_tables: usize,
}

#[workflow]
#[derive(Default)]
pub struct LakeIngestionWorkflow;

#[workflow_methods]
impl LakeIngestionWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: LakeIngestionInput,
    ) -> WorkflowResult<LakeIngestionOutput> {
        Ok(ctx
            .start_activity(
                JobActivities::run_lake_import,
                input.job_id,
                job_activity_options(15, 3),
            )
            .await?)
    }
}
