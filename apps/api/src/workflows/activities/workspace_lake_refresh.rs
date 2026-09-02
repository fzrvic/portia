use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};

use super::{activity_error, JobActivities};
use crate::{
    application::workspace_lake_refresh::WorkspaceLakeRefreshInput,
    workflows::activities::task_context::TemporalTaskContext,
};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    input: WorkspaceLakeRefreshInput,
) -> Result<(), ActivityError> {
    activities
        .workspace_lake_refresh_service
        .refresh(input, &TemporalTaskContext::new(ctx))
        .await
        .map_err(activity_error)
}
