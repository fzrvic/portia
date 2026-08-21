use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

use sqlx::{FromRow, PgPool};
use temporalio_macros::activities;
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use tokio::sync::Semaphore;
use tracing::{error, info};
use uuid::Uuid;

use crate::{
    models::QueryResult,
    repositories::{
        DatasetJobRepository, DatasetRepository, DbtMaterializationRepository,
        DbtProjectRepository, EnvironmentRepository, LakeChangeOutboxRepository, LakeJobRepository,
        LakeRepository, RawRepository, WorkspaceLakeRefreshRepository,
    },
    services::{
        dbt_runner::{DbtRunRequest, DbtRunResult},
        google_drive, kaggle, lake, object_storage, raw, sql_engine,
    },
};

use super::{
    dataset_reconciliation::DatasetReconciliationOutput,
    google_drive_import::GoogleDriveImportOutput, kaggle_import::KaggleImportOutput,
    lake_ingestion::LakeIngestionOutput, query_execution::QueryExecutionOutput,
};

pub struct JobActivities {
    pub pool: PgPool,
    pub kaggle_slots: Arc<Semaphore>,
    pub repository_slots: Arc<Semaphore>,
    pub query_slots: Arc<Semaphore>,
}

impl JobActivities {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            kaggle_slots: Arc::new(Semaphore::new(1)),
            repository_slots: Arc::new(Semaphore::new(1)),
            query_slots: Arc::new(Semaphore::new(2)),
        }
    }
}

fn activity_error(error: impl ToString) -> ActivityError {
    ActivityError::from(std::io::Error::other(error.to_string()))
}

fn restore_environment_backups(backups: &[(PathBuf, Option<PathBuf>)]) -> Result<(), String> {
    let mut first_error = None;
    for (stable, backup) in backups.iter().rev() {
        if stable.exists() {
            if let Err(error) = std::fs::remove_file(stable) {
                first_error.get_or_insert_with(|| error.to_string());
                continue;
            }
        }
        if let Some(backup) = backup {
            if backup.exists() {
                if let Err(error) = std::fs::rename(backup, stable) {
                    first_error.get_or_insert_with(|| error.to_string());
                }
            }
        }
    }
    first_error.map_or(Ok(()), Err)
}

#[activities]
impl JobActivities {
    #[activity]
    pub async fn run_kaggle_import(
        self: Arc<Self>,
        ctx: ActivityContext,
        job_id: Uuid,
    ) -> Result<KaggleImportOutput, ActivityError> {
        let _permit = self.kaggle_slots.acquire().await.map_err(activity_error)?;
        if ctx.is_cancelled() {
            return Err(ActivityError::cancelled());
        }
        ctx.record_heartbeat(vec![]);
        kaggle::execute_import(&self.pool, job_id)
            .await
            .map_err(activity_error)?;
        let (raw_asset_id, files_imported): (Uuid, i64) = sqlx::query_as(
            "SELECT dij.raw_asset_id, COUNT(rf.id) FROM dataset_import_jobs dij JOIN raw_files rf ON rf.raw_asset_id = dij.raw_asset_id WHERE dij.id = $1 GROUP BY dij.raw_asset_id",
        )
        .bind(job_id)
        .fetch_one(&self.pool)
        .await
        .map_err(activity_error)?;
        Ok(KaggleImportOutput {
            job_id,
            raw_asset_id,
            files_imported: files_imported as usize,
        })
    }

    #[activity]
    pub async fn run_google_drive_import(
        self: Arc<Self>,
        ctx: ActivityContext,
        job_id: Uuid,
    ) -> Result<GoogleDriveImportOutput, ActivityError> {
        let _permit = self.kaggle_slots.acquire().await.map_err(activity_error)?;
        if ctx.is_cancelled() {
            return Err(ActivityError::cancelled());
        }
        ctx.record_heartbeat(vec![]);
        google_drive::execute_import(&self.pool, job_id)
            .await
            .map_err(activity_error)?;
        let (raw_asset_id, files_imported): (Uuid, i64) = sqlx::query_as(
            "SELECT gdj.raw_asset_id, COUNT(rf.id) FROM google_drive_import_jobs gdj JOIN raw_files rf ON rf.raw_asset_id = gdj.raw_asset_id WHERE gdj.id = $1 GROUP BY gdj.raw_asset_id",
        )
        .bind(job_id)
        .fetch_one(&self.pool)
        .await
        .map_err(activity_error)?;
        Ok(GoogleDriveImportOutput {
            job_id,
            raw_asset_id,
            files_imported: files_imported as usize,
        })
    }

    #[activity]
    pub async fn run_lake_import(
        self: Arc<Self>,
        ctx: ActivityContext,
        job_id: Uuid,
    ) -> Result<LakeIngestionOutput, ActivityError> {
        let _permit = self
            .repository_slots
            .acquire()
            .await
            .map_err(activity_error)?;
        match self.run_lake_import_inner(&ctx, job_id).await {
            Ok(output) => Ok(output),
            Err(error) => {
                let _ = fail_job(&self.pool, "lake_import_jobs", job_id, &error).await;
                Err(activity_error(error))
            }
        }
    }

    #[activity]
    pub async fn run_dataset_reconciliation(
        self: Arc<Self>,
        ctx: ActivityContext,
        job_id: Uuid,
    ) -> Result<DatasetReconciliationOutput, ActivityError> {
        let _permit = self
            .repository_slots
            .acquire()
            .await
            .map_err(activity_error)?;
        match self.run_dataset_reconciliation_inner(&ctx, job_id).await {
            Ok(output) => Ok(output),
            Err(error) => {
                let _ = fail_job(&self.pool, "dataset_reconciliation_jobs", job_id, &error).await;
                Err(activity_error(error))
            }
        }
    }

    #[activity]
    pub async fn run_query_execution(
        self: Arc<Self>,
        ctx: ActivityContext,
        execution_id: Uuid,
    ) -> Result<QueryExecutionOutput, ActivityError> {
        let _permit = self.query_slots.acquire().await.map_err(activity_error)?;
        match self.run_query_inner(ctx, execution_id).await {
            Ok(output) => Ok(output),
            Err(error) => {
                let _ = sqlx::query("UPDATE query_executions SET status='FAILED', error_message=$2, completed_at=NOW() WHERE id=$1 AND status NOT IN ('COMPLETED','CANCELLED')")
                    .bind(execution_id).bind(&error).execute(&self.pool).await;
                notify_query(&self.pool, execution_id).await;
                Err(activity_error(error))
            }
        }
    }

    #[activity]
    /// Starts the durable run and builds the immutable request for the Python
    /// Temporal worker. This is deliberately the only stateful pre-execution
    /// operation; it keeps the external worker out of PostgreSQL.
    pub async fn prepare_dbt_materialization(
        self: Arc<Self>,
        ctx: ActivityContext,
        run_id: Uuid,
    ) -> Result<DbtRunRequest, ActivityError> {
        let repo =
            crate::repositories::PostgresDbtMaterializationRepository::new(self.pool.clone());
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
        if ctx.is_cancelled() {
            return Err(ActivityError::cancelled());
        }
        // The external activity owns periodic heartbeats while dbt is running.
        ctx.record_heartbeat(vec![]);
        let projects = crate::repositories::PostgresDbtProjectRepository::new(self.pool.clone());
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

    /// Imports a verified runner artifact and atomically promotes it to the
    /// Lake. This remains in the Rust bounded context with its DB transaction
    /// and outbox guarantees.
    #[activity]
    pub async fn promote_dbt_materialization(
        self: Arc<Self>,
        _ctx: ActivityContext,
        input: (Uuid, DbtRunResult),
    ) -> Result<(), ActivityError> {
        let (run_id, result) = input;
        let repo =
            crate::repositories::PostgresDbtMaterializationRepository::new(self.pool.clone());
        let run = repo
            .find_by_id(run_id)
            .await
            .map_err(activity_error)?
            .ok_or_else(|| activity_error("dbt materialization run not found"))?;
        if run.status == "CANCELLED" {
            return Err(ActivityError::cancelled());
        }
        let projects = crate::repositories::PostgresDbtProjectRepository::new(self.pool.clone());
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
                crate::services::observability::METRICS.promotion("failed");
                return Err(activity_error(error));
            }
        };
        let lake_repo = crate::repositories::PostgresLakeRepository::new(self.pool.clone());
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
            crate::services::observability::METRICS.promotion("failed");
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
        crate::services::observability::METRICS.promotion("completed");
        Ok(())
    }

    #[activity]
    pub async fn fail_dbt_materialization(
        self: Arc<Self>,
        _ctx: ActivityContext,
        input: (Uuid, String),
    ) -> Result<(), ActivityError> {
        let (run_id, error_message) = input;
        let repo =
            crate::repositories::PostgresDbtMaterializationRepository::new(self.pool.clone());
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

    #[activity]
    pub async fn run_workspace_lake_refresh(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: crate::workflows::workspace_lake_refresh::WorkspaceLakeRefreshInput,
    ) -> Result<(), ActivityError> {
        let jobs =
            crate::repositories::PostgresWorkspaceLakeRefreshRepository::new(self.pool.clone());
        if jobs
            .start(input.job_id)
            .await
            .map_err(activity_error)?
            .is_none()
        {
            return Ok(());
        }
        let started = Instant::now();
        info!(workspace_id = %input.workspace_id, job_id = %input.job_id, event_count = input.event_ids.len(), "workspace lake refresh started");
        let mut workspace_lock = match self.pool.begin().await {
            Ok(lock) => lock,
            Err(error) => {
                let _ = jobs.fail(input.job_id, &error.to_string()).await;
                return Err(activity_error(error));
            }
        };
        if let Err(error) = sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(input.workspace_id.to_string())
            .execute(&mut *workspace_lock)
            .await
        {
            let _ = workspace_lock.rollback().await;
            let _ = jobs.fail(input.job_id, &error.to_string()).await;
            return Err(activity_error(error));
        }
        let backups = Arc::new(Mutex::new(Vec::<(PathBuf, Option<PathBuf>)>::new()));
        let refresh: Result<(), ActivityError> = async {
            if ctx.is_cancelled() {
                return Err(ActivityError::cancelled());
            }
            let datasets = crate::repositories::PostgresDatasetRepository::new(self.pool.clone())
                .list(input.workspace_id)
                .await
                .map_err(activity_error)?;
            let tables = crate::repositories::PostgresLakeRepository::new(self.pool.clone())
                .list_lake_tables(input.workspace_id)
                .await
                .map_err(activity_error)?;
            let names: std::collections::HashMap<Uuid, String> = tables
                .into_iter()
                .map(|table| (table.id, table.name))
                .collect();
            let targeted_tables = match &input.scope {
                crate::domain::lake_refresh_scope::LakeRefreshScope::FullWorkspace => None,
                crate::domain::lake_refresh_scope::LakeRefreshScope::Tables(table_ids) => {
                    Some(table_ids.iter().copied().collect::<std::collections::HashSet<_>>())
                }
            };
            let mut memberships = Vec::new();
            for dataset in datasets {
                let refresh_dataset = targeted_tables.as_ref().is_none_or(|tables| {
                    dataset.table_ids.iter().any(|table_id| tables.contains(table_id))
                });
                if !refresh_dataset {
                    continue;
                }
                for table_id in dataset.table_ids {
                    if let Some(table_name) = names.get(&table_id) {
                        memberships.push((dataset.name.clone(), table_name.clone()));
                    }
                }
            }
            let environments =
                crate::repositories::PostgresEnvironmentRepository::new(self.pool.clone())
                    .list(input.workspace_id)
                    .await
                    .map_err(activity_error)?;
            let environment_ids: Vec<Uuid> = environments
                .iter()
                .map(|environment| environment.id)
                .collect();
            let preserve_unaffected_datasets = targeted_tables.is_some();
            info!(workspace_id = %input.workspace_id, scope = ?input.scope, dataset_relation_count = memberships.len(), "workspace lake refresh selected dataset relations");
            for environment in environments {
                if ctx.is_cancelled() {
                    return Err(ActivityError::cancelled());
                }
                if preserve_unaffected_datasets && memberships.is_empty() {
                    continue;
                }
                let provider = environment.provider_type.clone();
                let id = environment.id;
                let pairs = memberships.clone();
                let workspace = input.workspace_id;
                let staged = tokio::task::spawn_blocking(move || {
                    crate::services::reconciliation::build_reconciled_database(
                        workspace, id, &provider, &pairs, preserve_unaffected_datasets,
                    )
                })
                .await
                .map_err(|error| activity_error(error.to_string()))?
                .map_err(activity_error)?;
                let stable = crate::services::lake::environment_db_path(
                    environment.id,
                    &environment.provider_type,
                )
                .map_err(activity_error)?;
                let backup = stable.with_extension(format!("refresh.{}", input.job_id));
                if stable.exists() {
                    std::fs::rename(&stable, &backup).map_err(activity_error)?;
                }
                if let Err(error) = std::fs::rename(&staged, &stable) {
                    if backup.exists() {
                        let _ = std::fs::rename(&backup, &stable);
                    }
                    let _ = jobs.fail(input.job_id, &error.to_string()).await;
                    return Err(activity_error(error));
                }
                backups
                    .lock()
                    .expect("refresh backup lock poisoned")
                    .push((stable, if backup.exists() { Some(backup) } else { None }));
            }
            let outbox =
                crate::repositories::PostgresLakeChangeOutboxRepository::new(self.pool.clone());
            let lake_revision = outbox
                .max_revision(&input.event_ids)
                .await
                .map_err(activity_error)?;
            jobs.record_applied_revision(input.job_id, &environment_ids, lake_revision)
                .await
                .map_err(activity_error)?;
            outbox
                .acknowledge(&input.event_ids)
                .await
                .map_err(activity_error)?;
            jobs.complete(input.job_id).await.map_err(activity_error)
        }
        .await;
        let _ = workspace_lock.rollback().await;
        if let Err(error) = &refresh {
            {
                let backups = backups.lock().expect("refresh backup lock poisoned");
                let _ = restore_environment_backups(&backups);
            }
            error!(workspace_id = %input.workspace_id, job_id = %input.job_id, error = ?error, "workspace lake refresh failed");
            let _ = jobs.fail(input.job_id, &format!("{error:?}")).await;
            crate::services::observability::METRICS.refresh(refresh_scope(&input.scope), "failed");
            crate::services::observability::METRICS.refresh_duration(
                refresh_scope(&input.scope),
                "failed",
                started.elapsed().as_secs_f64(),
            );
        } else {
            for (_, backup) in backups.lock().expect("refresh backup lock poisoned").iter() {
                if let Some(backup) = backup {
                    let _ = std::fs::remove_file(backup);
                }
            }
            info!(workspace_id = %input.workspace_id, job_id = %input.job_id, "workspace lake refresh completed");
            crate::services::observability::METRICS
                .refresh(refresh_scope(&input.scope), "completed");
            crate::services::observability::METRICS.refresh_duration(
                refresh_scope(&input.scope),
                "completed",
                started.elapsed().as_secs_f64(),
            );
        }
        refresh
    }
}

fn refresh_scope(scope: &crate::domain::lake_refresh_scope::LakeRefreshScope) -> &'static str {
    match scope {
        crate::domain::lake_refresh_scope::LakeRefreshScope::FullWorkspace => "full",
        crate::domain::lake_refresh_scope::LakeRefreshScope::Tables(_) => "targeted",
    }
}

impl JobActivities {
    async fn run_lake_import_inner(
        &self,
        ctx: &ActivityContext,
        job_id: Uuid,
    ) -> Result<LakeIngestionOutput, String> {
        let job_repo = crate::repositories::PostgresLakeJobRepository::new(self.pool.clone());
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
        let raw_repo = crate::repositories::PostgresRawRepository::new(self.pool.clone());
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
                let table = crate::repositories::PostgresLakeRepository::new(self.pool.clone())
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
        let job_repo = crate::repositories::PostgresLakeJobRepository::new(self.pool.clone());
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

    async fn run_dataset_reconciliation_inner(
        &self,
        ctx: &ActivityContext,
        job_id: Uuid,
    ) -> Result<DatasetReconciliationOutput, String> {
        let dataset_job_repo =
            crate::repositories::PostgresDatasetJobRepository::new(self.pool.clone());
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
            let exists = crate::repositories::PostgresLakeRepository::new(self.pool.clone())
                .verify_lake_tables_exist(job.workspace_id, &requested_ids)
                .await
                .map_err(|e| e.to_string())?;
            if !exists {
                return Err("A selected lake table no longer exists".to_string());
            }
        }
        let repo = crate::repositories::PostgresDatasetRepository::new(self.pool.clone());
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
            "DELETE" => repo
                .delete(job.workspace_id, job.dataset_id)
                .await
                .map_err(|e| e.to_string())?,
            _ => return Err("Invalid reconciliation operation".to_string()),
        }
        dataset_job_repo
            .complete_reconciliation_job(job_id)
            .await
            .map_err(|e| e.to_string())?;
        Ok(DatasetReconciliationOutput { job_id })
    }

    async fn run_query_inner(
        &self,
        ctx: ActivityContext,
        execution_id: Uuid,
    ) -> Result<QueryExecutionOutput, String> {
        #[derive(FromRow)]
        struct Input {
            workspace_id: Uuid,
            environment_provider: Option<String>,
            environment_db_path: Option<String>,
            sql_text: String,
            status: String,
            cancel_requested: bool,
        }
        let input = sqlx::query_as::<_, Input>("SELECT workspace_id,environment_provider,environment_db_path,sql_text,status,cancel_requested FROM query_executions WHERE id=$1")
            .bind(execution_id).fetch_one(&self.pool).await.map_err(|e| e.to_string())?;
        if input.status == "COMPLETED" {
            let value: serde_json::Value =
                sqlx::query_scalar("SELECT result FROM query_executions WHERE id=$1")
                    .bind(execution_id)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| e.to_string())?;
            let result: QueryResult = serde_json::from_value(value).map_err(|e| e.to_string())?;
            return Ok(query_output(execution_id, result));
        }
        if input.cancel_requested || ctx.is_cancelled() {
            return Err("Query cancelled".to_string());
        }
        sqlx::query("UPDATE query_executions SET status='RUNNING', started_at=COALESCE(started_at,NOW()), error_message=NULL WHERE id=$1")
            .bind(execution_id).execute(&self.pool).await.map_err(|e| e.to_string())?;
        notify_query(&self.pool, execution_id).await;
        let interrupt = Arc::new(Mutex::new(None::<sql_engine::EngineInterrupt>));
        let cancel_interrupt = interrupt.clone();
        let cancel_ctx = ctx.clone();
        let cancel_watch = tokio::spawn(async move {
            cancel_ctx.cancelled().await;
            if let Ok(guard) = cancel_interrupt.lock() {
                if let Some(handle) = guard.as_ref() {
                    handle.interrupt();
                }
            }
        });
        let register_interrupt = move |handle| {
            if let Ok(mut slot) = interrupt.lock() {
                *slot = Some(handle);
            }
        };
        let result = sql_engine::query(
            input
                .environment_provider
                .ok_or_else(|| "Query provider is not configured".to_string())?,
            input
                .environment_db_path
                .ok_or_else(|| "Query database path is not configured".to_string())?,
            input.sql_text,
            register_interrupt,
        )
        .await;
        cancel_watch.abort();
        if ctx.is_cancelled() {
            sqlx::query("UPDATE query_executions SET status='CANCELLED', error_message='Query cancelled', completed_at=NOW() WHERE id=$1")
                .bind(execution_id).execute(&self.pool).await.map_err(|e| e.to_string())?;
            notify_query(&self.pool, execution_id).await;
            return Err("Query cancelled".to_string());
        }
        let status = if result.error.is_some() {
            "FAILED"
        } else {
            "COMPLETED"
        };
        let result_json = result
            .error
            .is_none()
            .then(|| serde_json::to_value(&result).map_err(|e| e.to_string()))
            .transpose()?;
        sqlx::query("UPDATE query_executions SET status=$2,result=$3,execution_time_ms=$4,row_count=$5,error_message=$6,completed_at=NOW() WHERE id=$1")
            .bind(execution_id).bind(status).bind(result_json).bind(result.execution_time_ms).bind(result.row_count as i32).bind(result.error.clone())
            .execute(&self.pool).await.map_err(|e| e.to_string())?;
        notify_query(&self.pool, execution_id).await;
        sqlx::query("DELETE FROM query_executions WHERE id IN (SELECT id FROM query_executions WHERE workspace_id=$1 AND status IN ('COMPLETED','FAILED','CANCELLED') ORDER BY executed_at DESC OFFSET 100)")
            .bind(input.workspace_id).execute(&self.pool).await.map_err(|e| e.to_string())?;
        Ok(query_output(execution_id, result))
    }
}

fn query_output(execution_id: Uuid, result: QueryResult) -> QueryExecutionOutput {
    QueryExecutionOutput {
        execution_id,
        columns: result.columns,
        rows: result.rows,
        row_count: result.row_count,
        execution_time_ms: result.execution_time_ms,
        truncated: result.truncated,
        error: result.error,
    }
}

async fn notify_query(pool: &PgPool, id: Uuid) {
    let _ = sqlx::query("SELECT pg_notify('query_execution_events', $1)")
        .bind(id.to_string())
        .execute(pool)
        .await;
}

async fn fail_job(pool: &PgPool, table: &str, id: Uuid, error: &str) -> Result<(), sqlx::Error> {
    match table {
        "lake_import_jobs" => {
            let repo = crate::repositories::PostgresLakeJobRepository::new(pool.clone());
            repo.fail_lake_import_job(id, error).await
        }
        "dataset_reconciliation_jobs" => {
            let repo = crate::repositories::PostgresDatasetJobRepository::new(pool.clone());
            repo.fail_reconciliation_job(id, error).await
        }
        _ => Ok(()),
    }
}
