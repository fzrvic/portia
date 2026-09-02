use std::sync::Arc;
use serde::{Deserialize, Serialize};
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, task_context::TemporalTaskContext, JobActivities};
use crate::{
    application::raw_import::kaggle::KaggleRawImportCommand,
    workflows::kaggle_import::KaggleImportOutput,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KaggleImportActivityInput {
    Legacy(Uuid),
    Command(KaggleRawImportCommand),
}

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    input: KaggleImportActivityInput,
) -> Result<KaggleImportOutput, ActivityError> {
    let output = match input {
        KaggleImportActivityInput::Legacy(job_id) => {
            activities
                .kaggle_raw_import_service
                .run(job_id, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
        KaggleImportActivityInput::Command(command) => {
            activities
                .kaggle_raw_import_service
                .run_command(command, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
    };
    Ok(KaggleImportOutput {
        job_id: output.job_id,
        raw_asset_id: output.raw_asset_id,
        files_imported: output.files_imported,
    })
}
