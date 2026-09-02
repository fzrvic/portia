use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, task_context::TemporalTaskContext, JobActivities};
use crate::workflows::dataset_reconciliation::DatasetReconciliationOutput;

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    job_id: Uuid,
) -> Result<DatasetReconciliationOutput, ActivityError> {
    let output = activities
        .dataset_reconciliation_service
        .run(job_id, &TemporalTaskContext::new(ctx))
        .await
        .map_err(activity_error)?;
    Ok(DatasetReconciliationOutput {
        job_id: output.job_id,
    })
}
