use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use tracing::{error, info};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{
    application::ports::{
        dbt::{DbtMaterializationRepository, DbtProjectRepository},
        lake::LakeRepository,
    },
    infrastructure::postgres::{
        PostgresDbtMaterializationRepository, PostgresDbtProjectRepository, PostgresLakeRepository,
    },
    infrastructure::temporal::dbt_runner::{DbtRunRequest, DbtRunResult},
    infrastructure::{duckdb::lake, storage::object_storage},
};

pub(super) async fn prepare(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    run_id: Uuid,
) -> Result<DbtRunRequest, ActivityError> {
    let repo = PostgresDbtMaterializationRepository::new(activities.pool.clone());
    let run = match repo.start(run_id).await.map_err(activity_error)? {
        Some(run) => run,
        None => {
            let existing = repo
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
    let projects = PostgresDbtProjectRepository::new(activities.pool.clone());
    let model = projects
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
    let repo = PostgresDbtMaterializationRepository::new(activities.pool.clone());
    let run = repo
        .find_by_id(run_id)
        .await
        .map_err(activity_error)?
        .ok_or_else(|| activity_error("dbt materialization run not found"))?;
    if run.status == "CANCELLED" {
        return Err(ActivityError::cancelled());
    }
    let projects = PostgresDbtProjectRepository::new(activities.pool.clone());
    let model = projects
        .find_model(run.workspace_id, run.project_id, run.model_id)
        .await
        .map_err(activity_error)?
        .ok_or_else(|| activity_error("dbt model not found"))?;
    let artifact = object_storage::get_object(&result.target_database_path)
        .await
        .map_err(activity_error)?;
    let path = std::env::temp_dir().join(format!("learnsql-dbt-run-{run_id}.duckdb"));
    tokio::fs::write(&path, artifact)
        .await
        .map_err(activity_error)?;
    let workspace_id = run.workspace_id;
    let relation = result.relation_name.clone();
    let lake_name = model.lake_table_name.clone();
    let import_path = path.clone();
    let imported = tokio::task::spawn_blocking(move || {
        lake::import_dbt_relation(workspace_id, &import_path, &relation, &lake_name, run_id)
    })
    .await
    .map_err(|error| activity_error(error.to_string()))?;
    let _ = tokio::fs::remove_file(&path).await;
    let promotion = match imported {
        Ok(promotion) => promotion,
        Err(error) => {
            crate::infrastructure::observability::METRICS.promotion("failed");
            return Err(activity_error(error));
        }
    };
    let lake_repo = PostgresLakeRepository::new(activities.pool.clone());
    if let Err(error) = lake_repo
        .register_dbt_materialization(
            run.workspace_id,
            run.model_id,
            run.revision_id,
            run_id,
            &model.lake_table_name,
            &result.relation_name,
            promotion.row_count,
            promotion.schema_json.clone(),
        )
        .await
    {
        let workspace_id = run.workspace_id;
        let lake_name = model.lake_table_name.clone();
        let backup = promotion.backup_table_name.clone();
        let rollback = tokio::task::spawn_blocking(move || {
            lake::rollback_dbt_promotion(workspace_id, &lake_name, backup.as_deref())
        })
        .await;
        let rollback_error = rollback
            .map_err(|join_error| join_error.to_string())
            .and_then(|result| result)
            .err();
        let message = rollback_error.map_or_else(
            || error.to_string(),
            |rollback_error| {
                format!("{error}; restoring prior Lake table failed: {rollback_error}")
            },
        );
        let _ = repo.fail(run_id, &message).await;
        crate::infrastructure::observability::METRICS.promotion("failed");
        return Err(activity_error(message));
    }
    repo.complete(
        run_id,
        &result.relation_name,
        &result.target_database_path,
        &result.manifest_key,
        &result.run_results_key,
        &result.logs_key,
    )
    .await
    .map_err(activity_error)?;
    let backup = promotion.backup_table_name.clone();
    if let Err(cleanup_error) = tokio::task::spawn_blocking(move || {
        lake::finalize_dbt_promotion(workspace_id, backup.as_deref())
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result)
    {
        error!(run_id = %run_id, %cleanup_error, "could not remove dbt Lake promotion backup");
    }
    info!(run_id = %run_id, workspace_id = %run.workspace_id, model_id = %run.model_id, lake_table = %model.lake_table_name, row_count = promotion.row_count, "dbt materialization completed");
    crate::infrastructure::observability::METRICS.promotion("completed");
    Ok(())
}

pub(super) async fn fail(
    activities: Arc<JobActivities>,
    _ctx: ActivityContext,
    input: (Uuid, String),
) -> Result<(), ActivityError> {
    let (run_id, error_message) = input;
    let repo = PostgresDbtMaterializationRepository::new(activities.pool.clone());
    if repo
        .find_by_id(run_id)
        .await
        .map_err(activity_error)?
        .is_some_and(|run| run.status != "CANCELLED")
    {
        repo.fail(run_id, &error_message)
            .await
            .map_err(activity_error)?;
        error!(run_id = %run_id, %error_message, "dbt materialization failed");
    }
    Ok(())
}
