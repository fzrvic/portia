use std::{collections::HashMap, sync::Arc};

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{
    application::ports::{
        lake::{LakeJobRepository, LakeRepository},
        raw::RawRepository,
    },
    infrastructure::{
        duckdb::lake,
        postgres::{PostgresLakeJobRepository, PostgresLakeRepository, PostgresRawRepository},
        storage::raw,
    },
    workflows::lake_ingestion::LakeIngestionOutput,
};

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
    match run_inner(&activities, &ctx, job_id).await {
        Ok(output) => Ok(output),
        Err(error) => {
            let repo = PostgresLakeJobRepository::new(activities.pool.clone());
            let _ = repo.fail_lake_import_job(job_id, &error).await;
            Err(activity_error(error))
        }
    }
}

async fn run_inner(
    activities: &JobActivities,
    ctx: &ActivityContext,
    job_id: Uuid,
) -> Result<LakeIngestionOutput, String> {
    let job_repo = PostgresLakeJobRepository::new(activities.pool.clone());
    let job = job_repo
        .start_lake_import_job(job_id)
        .await
        .map_err(|e| e.to_string())?;
    let job = match job {
        Some(job) => job,
        None => job_repo
            .find_lake_import_job_by_id(job_id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Lake import job not found".to_string())?,
    };
    if job.status == "COMPLETED" {
        let ids: Vec<Uuid> =
            serde_json::from_value(job.created_table_ids).map_err(|e| e.to_string())?;
        return Ok(LakeIngestionOutput {
            job_id,
            workspace_id: job.workspace_id,
            created_tables: ids.len(),
        });
    }
    let raw_file_ids: Vec<Uuid> =
        serde_json::from_value(job.raw_file_ids).map_err(|e| e.to_string())?;
    let names: HashMap<Uuid, String> =
        serde_json::from_value(job.table_names).map_err(|e| e.to_string())?;
    let raw_repo = PostgresRawRepository::new(activities.pool.clone());
    let files = raw_repo
        .get_raw_files_by_ids(job.workspace_id, &raw_file_ids)
        .await
        .map_err(|e| e.to_string())?;
    if files.len() != raw_file_ids.len() {
        return Err("A selected raw file was not found".to_string());
    }
    let mut created_ids = Vec::new();
    for file in files {
        if ctx.is_cancelled() {
            return Err("Lake import cancelled".to_string());
        }
        ctx.record_heartbeat(vec![]);
        raw::hydrate_asset(file.raw_asset_id).await?;
        let requested = names.get(&file.id).cloned().unwrap_or_else(|| {
            std::path::Path::new(&file.relative_path)
                .file_stem()
                .and_then(|v| v.to_str())
                .unwrap_or("table")
                .to_string()
        });
        let workspace_id = job.workspace_id;
        let file_for_import = file.clone();
        let imported = tokio::task::spawn_blocking(move || {
            lake::import_file(workspace_id, &file_for_import, &requested)
        })
        .await
        .map_err(|e| e.to_string())??;
        for (name, row_count, schema_json, source_table_name) in imported {
            let table = PostgresLakeRepository::new(activities.pool.clone())
                .register_raw_file_table(
                    job.workspace_id,
                    file.id,
                    &name,
                    source_table_name.as_deref(),
                    row_count,
                    schema_json,
                )
                .await
                .map_err(|error| error.to_string())?;
            created_ids.push(table.id);
        }
    }
    job_repo
        .complete_lake_import_job(job_id, &created_ids)
        .await
        .map_err(|e| e.to_string())?;
    Ok(LakeIngestionOutput {
        job_id,
        workspace_id: job.workspace_id,
        created_tables: created_ids.len(),
    })
}
