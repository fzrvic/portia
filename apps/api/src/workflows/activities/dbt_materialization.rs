use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use tracing::{error, info};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::application::ports::dbt_runner::{DbtRunRequest, DbtRunResult};

pub(super) async fn prepare(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    run_id: Uuid,
) -> Result<DbtRunRequest, ActivityError> {
    let run = match activities
        .dbt_materialization_repo
        .start(run_id)
        .await
        .map_err(activity_error)?
    {
        Some(run) => run,
        None => {
            let existing = activities
                .dbt_materialization_repo
                .find_by_id(run_id)
                .await
                .map_err(activity_error)?
                .ok_or_else(|| activity_error("dbt materialization run not found"))?;
            if existing.status == "COMPLETED" {
                return Err(activity_error("dbt materialization already completed"));
            }
            return Err(activity_error(format!(
                "dbt materialization run is not startable from status {}",
                existing.status
            )));
        }
    };
    info!(run_id = %run.id, workspace_id = %run.workspace_id, project_id = %run.project_id, model_id = %run.model_id, revision_id = %run.revision_id, "dbt materialization started");
    info!(run_id = %run.id, workspace_id = %run.workspace_id, project_id = %run.project_id, model_id = %run.model_id, revision_id = %run.revision_id, "dbt materialization started");
    if ctx.is_cancelled() {
        return Err(ActivityError::cancelled());
    }
    ctx.record_heartbeat(vec![]);
    let model = activities
        .dbt_project_repo
        .find_model(run.workspace_id, run.project_id, run.model_id)
        .await
        .map_err(activity_error)?
        .ok_or_else(|| activity_error("dbt model not found"))?;
    Ok(DbtRunRequest {
        run_id,
        workspace_id: run.workspace_id,
        project_id: run.project_id,
        revision_id: run.revision_id,
        model_id: run.model_id,
        model_name: model.name,
        test_definitions: model.test_definitions,
    })
}

pub(super) async fn promote(
    activities: Arc<JobActivities>,
    _ctx: ActivityContext,
    input: (Uuid, DbtRunResult),
) -> Result<(), ActivityError> {
    let (run_id, result) = input;
    activities
        .dbt_lake_promotion_service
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
    if activities
        .dbt_materialization_repo
        .find_by_id(run_id)
        .await
        .map_err(activity_error)?
        .is_some_and(|run| run.status != "CANCELLED")
    {
        activities
            .dbt_materialization_repo
            .fail(run_id, &error_message)
            .await
            .map_err(activity_error)?;
        error!(run_id = %run_id, %error_message, "dbt materialization failed");
    }
    Ok(())
}
