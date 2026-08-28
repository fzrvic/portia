use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{
    infrastructure::imports::google_drive, workflows::google_drive_import::GoogleDriveImportOutput,
};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    job_id: Uuid,
) -> Result<GoogleDriveImportOutput, ActivityError> {
    let _permit = activities
        .kaggle_slots
        .acquire()
        .await
        .map_err(activity_error)?;
    if ctx.is_cancelled() {
        return Err(ActivityError::cancelled());
    }
    ctx.record_heartbeat(vec![]);
    google_drive::execute_import(&activities.pool, job_id)
        .await
        .map_err(activity_error)?;
    let (raw_asset_id, files_imported) = activities
        .google_drive_job_repo
        .get_imported_file_count(job_id)
        .await
        .map_err(activity_error)?
        .ok_or_else(|| activity_error("Google Drive import job not found"))?;
    Ok(GoogleDriveImportOutput {
        job_id,
        raw_asset_id,
        files_imported,
    })
}
