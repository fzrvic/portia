use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, task_context::TemporalTaskContext, JobActivities};
use crate::application::dbt_materialization::{DbtRunRequest, DbtRunResult};

pub(super) async fn prepare(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    run_id: Uuid,
) -> Result<DbtRunRequest, ActivityError> {
    activities
        .dbt_materialization_service
        .prepare(run_id, &TemporalTaskContext::new(ctx))
        .await
        .map_err(activity_error)
}

pub(super) async fn promote(
    activities: Arc<JobActivities>,
    _ctx: ActivityContext,
    input: (Uuid, DbtRunResult),
) -> Result<(), ActivityError> {
    let (run_id, result) = input;
    activities
        .dbt_materialization_service
        .promote(run_id, result)
        .await
        .map_err(activity_error)
}

pub(super) async fn fail(
    activities: Arc<JobActivities>,
    _ctx: ActivityContext,
    input: (Uuid, String),
) -> Result<(), ActivityError> {
    let (run_id, error_message) = input;
    activities
        .dbt_materialization_service
        .fail(run_id, &error_message)
        .await
        .map_err(activity_error)
}
