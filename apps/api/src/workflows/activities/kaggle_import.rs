use std::sync::Arc;

use sqlx::PgPool;
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{infrastructure::imports::kaggle, workflows::kaggle_import::KaggleImportOutput};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    job_id: Uuid,
) -> Result<KaggleImportOutput, ActivityError> {
    let _permit = activities
        .kaggle_slots
        .acquire()
        .await
        .map_err(activity_error)?;
    if ctx.is_cancelled() {
        return Err(ActivityError::cancelled());
    }
    ctx.record_heartbeat(vec![]);
    kaggle::execute_import(&activities.pool, job_id)
        .await
        .map_err(activity_error)?;
    let (raw_asset_id, files_imported) = imported_file_count(&activities.pool, job_id).await?;
    Ok(KaggleImportOutput {
        job_id,
        raw_asset_id,
        files_imported,
    })
}

async fn imported_file_count(pool: &PgPool, job_id: Uuid) -> Result<(Uuid, usize), ActivityError> {
    let (raw_asset_id, files_imported): (Uuid, i64) = sqlx::query_as(
        "SELECT dij.raw_asset_id, COUNT(rf.id) FROM dataset_import_jobs dij JOIN raw_files rf ON rf.raw_asset_id = dij.raw_asset_id WHERE dij.id = $1 GROUP BY dij.raw_asset_id",
    )
    .bind(job_id)
    .fetch_one(pool)
    .await
    .map_err(activity_error)?;
    Ok((raw_asset_id, files_imported as usize))
}
