use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{
    application::ports::task::TaskContext, workflows::lake_ingestion::LakeIngestionOutput,
};

struct TemporalTaskContext(ActivityContext);

impl TaskContext for TemporalTaskContext {
    fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }

    fn heartbeat(&self) {
        self.0.record_heartbeat(vec![]);
    }
}

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    job_id: Uuid,
) -> Result<LakeIngestionOutput, ActivityError> {
    let _permit = activities
        .repository_slots
        .acquire()
        .await
        .map_err(activity_error)?;
    let result = activities
        .lake_ingestion_service
        .run(job_id, &TemporalTaskContext(ctx))
        .await
        .map_err(activity_error)?;
    Ok(LakeIngestionOutput {
        job_id: result.job_id,
        workspace_id: result.workspace_id,
        created_tables: result.created_tables,
    })
}
