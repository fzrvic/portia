use super::{activities::JobActivities, dbt_materialization_activity_options};
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbtMaterializationInput {
    pub run_id: Uuid,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbtMaterializationOutput {
    pub run_id: Uuid,
}
#[workflow]
#[derive(Default)]
pub struct DbtMaterializationWorkflow;
#[workflow_methods]
impl DbtMaterializationWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: DbtMaterializationInput,
    ) -> WorkflowResult<DbtMaterializationOutput> {
        ctx.start_activity(
            JobActivities::run_dbt_materialization,
            input.run_id,
            dbt_materialization_activity_options(),
        )
        .await?;
        Ok(DbtMaterializationOutput {
            run_id: input.run_id,
        })
    }
}
