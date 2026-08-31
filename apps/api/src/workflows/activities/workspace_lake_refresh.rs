use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};

use super::{activity_error, JobActivities};
use crate::application::ports::{
    task::TaskContext, workspace_lake_refresh::WorkspaceLakeRefreshInput,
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
    input: WorkspaceLakeRefreshInput,
) -> Result<(), ActivityError> {
    activities
        .workspace_lake_refresh_service
        .refresh(input, &TemporalTaskContext(ctx))
        .await
        .map_err(activity_error)
}
