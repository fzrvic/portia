use std::sync::Arc;
use serde::{Deserialize, Serialize};
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, task_context::TemporalTaskContext, JobActivities};
use crate::{
    application::raw_import::google_drive::GoogleDriveRawImportCommand,
    workflows::google_drive_import::GoogleDriveImportOutput,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum GoogleDriveImportActivityInput {
    Legacy(Uuid),
    Command(GoogleDriveRawImportCommand),
}

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    input: GoogleDriveImportActivityInput,
) -> Result<GoogleDriveImportOutput, ActivityError> {
    let output = match input {
        GoogleDriveImportActivityInput::Legacy(job_id) => {
            activities
                .google_drive_raw_import_service
                .run(job_id, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
        GoogleDriveImportActivityInput::Command(command) => {
            activities
                .google_drive_raw_import_service
                .run_command(command, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
    };
    Ok(GoogleDriveImportOutput {
        job_id: output.job_id,
        raw_asset_id: output.raw_asset_id,
        files_imported: output.files_imported,
    })
}
