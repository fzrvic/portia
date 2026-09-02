use std::sync::Arc;
use serde::{Deserialize, Serialize};
use temporalio_sdk::activities::{ActivityContext, ActivityError};

use super::{activity_error, JobActivities};
use crate::{
    application::workspace_lake_refresh::{WorkspaceLakeRefreshCommand, WorkspaceLakeRefreshInput},
    workflows::activities::task_context::TemporalTaskContext,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WorkspaceLakeRefreshActivityInput {
    Legacy(WorkspaceLakeRefreshInput),
    Command(WorkspaceLakeRefreshCommand),
}

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    input: WorkspaceLakeRefreshActivityInput,
) -> Result<(), ActivityError> {
    let refresh_input: WorkspaceLakeRefreshInput = match input {
        WorkspaceLakeRefreshActivityInput::Legacy(inp) => inp,
        WorkspaceLakeRefreshActivityInput::Command(cmd) => cmd.into(),
    };
    activities
        .workspace_lake_refresh_service
        .refresh(refresh_input, &TemporalTaskContext::new(ctx))
        .await
        .map_err(activity_error)
}
