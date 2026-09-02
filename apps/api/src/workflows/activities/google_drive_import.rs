use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, task_context::TemporalTaskContext, JobActivities};
use crate::workflows::google_drive_import::GoogleDriveImportOutput;

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    job_id: Uuid,
) -> Result<GoogleDriveImportOutput, ActivityError> {
    let output = activities
        .google_drive_raw_import_service
        .run(job_id, &TemporalTaskContext::new(ctx))
        .await
        .map_err(activity_error)?;
    Ok(GoogleDriveImportOutput {
        job_id: output.job_id,
        raw_asset_id: output.raw_asset_id,
        files_imported: output.files_imported,
    })
}
