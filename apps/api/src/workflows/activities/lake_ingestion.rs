use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::workflows::{
    activities::task_context::TemporalTaskContext, lake_ingestion::LakeIngestionOutput,
};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    job_id: Uuid,
) -> Result<LakeIngestionOutput, ActivityError> {
    let result = activities
        .lake_ingestion_service
        .run(job_id, &TemporalTaskContext::new(ctx))
        .await
        .map_err(activity_error)?;
    Ok(LakeIngestionOutput {
        job_id: result.job_id,
        workspace_id: result.workspace_id,
        created_tables: result.created_tables,
    })
}
