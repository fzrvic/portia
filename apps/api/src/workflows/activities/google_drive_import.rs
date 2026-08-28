use std::sync::Arc;

use sqlx::PgPool;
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
    let (raw_asset_id, files_imported) = imported_file_count(&activities.pool, job_id).await?;
    Ok(GoogleDriveImportOutput {
        job_id,
        raw_asset_id,
        files_imported,
    })
}

async fn imported_file_count(pool: &PgPool, job_id: Uuid) -> Result<(Uuid, usize), ActivityError> {
    let (raw_asset_id, files_imported): (Uuid, i64) = sqlx::query_as(
        "SELECT gdj.raw_asset_id, COUNT(rf.id) FROM google_drive_import_jobs gdj JOIN raw_files rf ON rf.raw_asset_id = gdj.raw_asset_id WHERE gdj.id = $1 GROUP BY gdj.raw_asset_id",
    )
    .bind(job_id)
    .fetch_one(pool)
    .await
    .map_err(activity_error)?;
    Ok((raw_asset_id, files_imported as usize))
}
