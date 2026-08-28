use std::sync::Arc;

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
    let (raw_asset_id, files_imported) = activities
        .raw_job_repo
        .get_imported_file_count(job_id)
        .await
        .map_err(activity_error)?
        .ok_or_else(|| activity_error("Kaggle dataset import job not found"))?;
    Ok(KaggleImportOutput {
        job_id,
        raw_asset_id,
        files_imported,
    })
}
