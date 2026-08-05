use super::{activities::JobActivities, job_activity_options};
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarehouseMaterializationInput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Option<Uuid>,
    pub snapshot_id: Uuid,
    pub provider_type: String,
    pub dataset_id: String,
    pub lake_table_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarehouseMaterializationOutput {
    pub snapshot_path: String,
    pub env_db_path: Option<String>,
}

#[workflow]
#[derive(Default)]
pub struct WarehouseMaterializationWorkflow;

#[workflow_methods]
impl WarehouseMaterializationWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: WarehouseMaterializationInput,
    ) -> WorkflowResult<WarehouseMaterializationOutput> {
        Ok(ctx
            .start_activity(
                JobActivities::run_warehouse_load,
                input.job_id,
                job_activity_options(15, 3),
            )
            .await?)
    }
}
