use super::{activities::JobActivities, job_activity_options};
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetReconciliationInput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetReconciliationOutput {
    pub job_id: Uuid,
}
#[workflow]
#[derive(Default)]
pub struct DatasetReconciliationWorkflow;
#[workflow_methods]
impl DatasetReconciliationWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: DatasetReconciliationInput,
    ) -> WorkflowResult<DatasetReconciliationOutput> {
        Ok(ctx
            .start_activity(
                JobActivities::run_dataset_reconciliation,
                input.job_id,
                job_activity_options(15, 3),
            )
            .await?)
    }
}
