use std::sync::Arc;
use serde::{Deserialize, Serialize};
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, task_context::TemporalTaskContext, JobActivities};
use crate::{
    application::dataset_reconciliation::DatasetReconciliationCommand,
    workflows::dataset_reconciliation::DatasetReconciliationOutput,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DatasetReconciliationActivityInput {
    Legacy(Uuid),
    Command(DatasetReconciliationCommand),
}

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    input: DatasetReconciliationActivityInput,
) -> Result<DatasetReconciliationOutput, ActivityError> {
    let output = match input {
        DatasetReconciliationActivityInput::Legacy(job_id) => {
            activities
                .dataset_reconciliation_service
                .run(job_id, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
        DatasetReconciliationActivityInput::Command(command) => {
            activities
                .dataset_reconciliation_service
                .run_command(command, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
    };
    Ok(DatasetReconciliationOutput {
        job_id: output.job_id,
    })
}
