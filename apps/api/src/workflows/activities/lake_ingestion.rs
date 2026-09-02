use std::sync::Arc;
use serde::{Deserialize, Serialize};
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{
    application::lake_ingestion::LakeIngestionCommand,
    workflows::{
        activities::task_context::TemporalTaskContext, lake_ingestion::LakeIngestionOutput,
    },
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LakeIngestionActivityInput {
    Legacy(Uuid),
    Command(LakeIngestionCommand),
}

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    input: LakeIngestionActivityInput,
) -> Result<LakeIngestionOutput, ActivityError> {
    let result = match input {
        LakeIngestionActivityInput::Legacy(job_id) => {
            activities
                .lake_ingestion_service
                .run(job_id, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
        LakeIngestionActivityInput::Command(command) => {
            activities
                .lake_ingestion_service
                .run_command(command, &TemporalTaskContext::new(ctx))
                .await
                .map_err(activity_error)?
        }
    };
    Ok(LakeIngestionOutput {
        job_id: result.job_id,
        workspace_id: result.workspace_id,
        created_tables: result.created_tables,
    })
}
