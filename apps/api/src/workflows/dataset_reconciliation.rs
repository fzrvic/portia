use super::{
    activities::{DatasetReconciliationActivityInput, JobActivities},
    job_activity_options,
};
use crate::application::dataset_reconciliation::DatasetReconciliationCommand;
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetReconciliationInput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    #[serde(default)]
    pub dataset_id: Option<Uuid>,
    #[serde(default)]
    pub operation: Option<String>,
    #[serde(default)]
    pub requested_name: Option<String>,
    #[serde(default)]
    pub requested_description: Option<String>,
    #[serde(default)]
    pub requested_table_ids: Option<Vec<Uuid>>,
}

impl DatasetReconciliationInput {
    pub fn legacy(job_id: Uuid, workspace_id: Uuid) -> Self {
        Self {
            job_id,
            workspace_id,
            dataset_id: None,
            operation: None,
            requested_name: None,
            requested_description: None,
            requested_table_ids: None,
        }
    }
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
        let activity_input = match (input.dataset_id, input.operation) {
            (Some(dataset_id), Some(operation)) => {
                let cmd = DatasetReconciliationCommand {
                    job_id: input.job_id,
                    workspace_id: input.workspace_id,
                    dataset_id,
                    operation,
                    requested_name: input.requested_name,
                    requested_description: input.requested_description,
                    requested_table_ids: input.requested_table_ids.unwrap_or_default(),
                };
                DatasetReconciliationActivityInput::Command(cmd)
            }
            _ => DatasetReconciliationActivityInput::Legacy(input.job_id),
        };

        Ok(ctx
            .start_activity(
                JobActivities::run_dataset_reconciliation,
                activity_input,
                job_activity_options(15, 3),
            )
            .await?)
    }
}
