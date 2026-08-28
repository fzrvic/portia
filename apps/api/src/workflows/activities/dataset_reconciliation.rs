use std::sync::Arc;

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{
    application::ports::{
        dataset::{DatasetJobRepository, DatasetRepository},
        lake::LakeRepository,
    },
    infrastructure::postgres::{
        PostgresDatasetJobRepository, PostgresDatasetRepository, PostgresLakeRepository,
    },
    workflows::dataset_reconciliation::DatasetReconciliationOutput,
};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    job_id: Uuid,
) -> Result<DatasetReconciliationOutput, ActivityError> {
    let _permit = activities
        .repository_slots
        .acquire()
        .await
        .map_err(activity_error)?;
    match run_inner(&activities, &ctx, job_id).await {
        Ok(output) => Ok(output),
        Err(error) => {
            let repo = PostgresDatasetJobRepository::new(activities.pool.clone());
            let _ = repo.fail_reconciliation_job(job_id, &error).await;
            Err(activity_error(error))
        }
    }
}

async fn run_inner(
    activities: &JobActivities,
    ctx: &ActivityContext,
    job_id: Uuid,
) -> Result<DatasetReconciliationOutput, String> {
    let dataset_job_repo = PostgresDatasetJobRepository::new(activities.pool.clone());
    let job = dataset_job_repo
        .start_reconciliation_job(job_id)
        .await
        .map_err(|e| e.to_string())?;
    let job = match job {
        Some(job) => job,
        None => dataset_job_repo
            .find_reconciliation_job_by_id(job_id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Dataset reconciliation job not found".to_string())?,
    };
    if job.status == "COMPLETED" {
        return Ok(DatasetReconciliationOutput { job_id });
    }
    if ctx.is_cancelled() {
        return Err("Dataset reconciliation cancelled".to_string());
    }
    ctx.record_heartbeat(vec![]);
    let requested_ids: Vec<Uuid> =
        serde_json::from_value(job.requested_table_ids.clone()).map_err(|e| e.to_string())?;
    if job.operation != "DELETE" {
        let exists = PostgresLakeRepository::new(activities.pool.clone())
            .verify_lake_tables_exist(job.workspace_id, &requested_ids)
            .await
            .map_err(|e| e.to_string())?;
        if !exists {
            return Err("A selected lake table no longer exists".to_string());
        }
    }
    let repo = PostgresDatasetRepository::new(activities.pool.clone());
    match job.operation.as_str() {
        "CREATE" => {
            repo.create(
                job.dataset_id,
                job.workspace_id,
                job.requested_name
                    .clone()
                    .ok_or("Dataset name is missing")?,
                job.requested_description.clone(),
                requested_ids,
            )
            .await
            .map_err(|e| e.to_string())?;
        }
        "UPDATE" => {
            repo.update(
                job.workspace_id,
                job.dataset_id,
                job.requested_description.clone(),
                requested_ids,
            )
            .await
            .map_err(|e| e.to_string())?;
        }
        "DELETE" => {
            repo.delete(job.workspace_id, job.dataset_id)
                .await
                .map_err(|e| e.to_string())?;
        }
        _ => return Err("Invalid reconciliation operation".to_string()),
    }
    dataset_job_repo
        .complete_reconciliation_job(job_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(DatasetReconciliationOutput { job_id })
}
