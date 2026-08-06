use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sqlx::{FromRow, PgPool};
use temporalio_macros::activities;
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::{
    models::{
        DataEnvironment, DatasetReconciliationJob, LakeImportJob, LakeTable, QueryResult, RawFile,
    },
    services::{kaggle, repository, sql_engine},
};

use super::{
    dataset_reconciliation::DatasetReconciliationOutput, kaggle_import::KaggleImportOutput,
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

fn remove_staged_databases(staged: &[(DataEnvironment, PathBuf)]) {
    for (_, path) in staged {
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
    }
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
}

impl JobActivities {
    async fn run_lake_import_inner(
        &self,
        ctx: &ActivityContext,
        job_id: Uuid,
    ) -> Result<LakeIngestionOutput, String> {
        let job = sqlx::query_as::<_, LakeImportJob>(
            "UPDATE lake_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), error_message = NULL WHERE id = $1 AND status <> 'COMPLETED' RETURNING *",
        )
        .bind(job_id).fetch_optional(&self.pool).await.map_err(|e| e.to_string())?;
        let job = match job {
            Some(job) => job,
            None => {
                sqlx::query_as::<_, LakeImportJob>("SELECT * FROM lake_import_jobs WHERE id = $1")
                    .bind(job_id)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| e.to_string())?
            }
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
        let files = sqlx::query_as::<_, RawFile>(
            "SELECT rf.* FROM raw_files rf JOIN raw_assets ra ON ra.id = rf.raw_asset_id WHERE ra.workspace_id = $1 AND rf.id = ANY($2)",
        ).bind(job.workspace_id).bind(&raw_file_ids).fetch_all(&self.pool).await.map_err(|e| e.to_string())?;
        if files.len() != raw_file_ids.len() {
            return Err("A selected raw file was not found".to_string());
        }
        let mut created_ids = Vec::new();
        for file in files {
            if ctx.is_cancelled() {
                return Err("Lake import cancelled".to_string());
            }
            ctx.record_heartbeat(vec![]);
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
                repository::import_file(workspace_id, &file_for_import, &requested)
            })
            .await
            .map_err(|e| e.to_string())??;
            for (name, row_count, schema_json, source_table_name) in imported {
                let table = sqlx::query_as::<_, LakeTable>(
                    "INSERT INTO lake_tables (workspace_id, raw_file_id, source_table_name, name, row_count, schema_json) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (workspace_id,name) DO UPDATE SET row_count=EXCLUDED.row_count, schema_json=EXCLUDED.schema_json, source_table_name=EXCLUDED.source_table_name WHERE lake_tables.raw_file_id=EXCLUDED.raw_file_id RETURNING *",
                ).bind(job.workspace_id).bind(file.id).bind(source_table_name).bind(name).bind(row_count).bind(schema_json)
                 .fetch_optional(&self.pool).await.map_err(|e| e.to_string())?
                 .ok_or_else(|| "Lake table name already exists".to_string())?;
                created_ids.push(table.id);
            }
        }
        sqlx::query("UPDATE lake_import_jobs SET status='COMPLETED', created_table_ids=$2, completed_at=NOW(), error_message=NULL WHERE id=$1")
            .bind(job_id).bind(serde_json::to_value(&created_ids).map_err(|e| e.to_string())?).execute(&self.pool).await.map_err(|e| e.to_string())?;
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
        let job = sqlx::query_as::<_, DatasetReconciliationJob>(
            "UPDATE dataset_reconciliation_jobs SET status='RUNNING', started_at=COALESCE(started_at,NOW()), error_message=NULL WHERE id=$1 AND status <> 'COMPLETED' RETURNING *",
        ).bind(job_id).fetch_optional(&self.pool).await.map_err(|e| e.to_string())?;
        let job = match job {
            Some(job) => job,
            None => sqlx::query_as::<_, DatasetReconciliationJob>(
                "SELECT * FROM dataset_reconciliation_jobs WHERE id=$1",
            )
            .bind(job_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| e.to_string())?,
        };
        if job.status == "COMPLETED" {
            return Ok(DatasetReconciliationOutput { job_id });
        }
        let mut workspace_lock = self.pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(job.workspace_id.to_string())
            .execute(&mut *workspace_lock)
            .await
            .map_err(|e| e.to_string())?;
        if ctx.is_cancelled() {
            return Err("Dataset reconciliation cancelled".to_string());
        }
        ctx.record_heartbeat(vec![]);
        let requested_ids: Vec<Uuid> =
            serde_json::from_value(job.requested_table_ids.clone()).map_err(|e| e.to_string())?;
        let mut memberships: Vec<(String, String)> = sqlx::query_as("SELECT d.name,lt.name FROM repository_datasets d JOIN repository_dataset_tables dt ON dt.dataset_id=d.id JOIN lake_tables lt ON lt.id=dt.lake_table_id WHERE d.workspace_id=$1 AND d.id <> $2 ORDER BY d.name,lt.name")
            .bind(job.workspace_id)
            .bind(job.dataset_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        if job.operation != "DELETE" {
            let name = job
                .requested_name
                .clone()
                .ok_or("Dataset name is missing")?;
            let requested: Vec<(String, String)> = sqlx::query_as("SELECT $1, name FROM lake_tables WHERE workspace_id=$2 AND id=ANY($3) ORDER BY name")
                .bind(name)
                .bind(job.workspace_id)
                .bind(&requested_ids)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
            if requested.len() != requested_ids.len() || requested.is_empty() {
                return Err("A selected lake table no longer exists".to_string());
            }
            memberships.extend(requested);
        }
        let environments = sqlx::query_as::<_, DataEnvironment>(
            "SELECT * FROM data_environments WHERE workspace_id=$1 ORDER BY id FOR UPDATE",
        )
        .bind(job.workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        // A retry can begin after a worker stopped between file cutover and metadata commit.
        // Restore the job-specific backups before rebuilding the requested state.
        for environment in &environments {
            let stable =
                repository::environment_db_path(environment.id, &environment.provider_type)?;
            let backup = stable.with_extension(format!("backup.{job_id}"));
            if backup.exists() {
                if stable.exists() {
                    std::fs::remove_file(&stable).map_err(|e| e.to_string())?;
                }
                std::fs::rename(backup, stable).map_err(|e| e.to_string())?;
            }
        }

        let mut staged = Vec::new();
        for environment in &environments {
            if ctx.is_cancelled() {
                remove_staged_databases(&staged);
                return Err("Dataset reconciliation cancelled".to_string());
            }
            ctx.record_heartbeat(vec![]);
            let provider = environment.provider_type.clone();
            let pairs = memberships.clone();
            let workspace = job.workspace_id;
            let environment_id = environment.id;
            let stage = tokio::task::spawn_blocking(move || {
                repository::build_reconciled_database(workspace, environment_id, &provider, &pairs)
            })
            .await
            .map_err(|e| e.to_string())?;
            match stage {
                Ok(stage) => staged.push((environment.clone(), stage)),
                Err(error) => {
                    remove_staged_databases(&staged);
                    return Err(error);
                }
            }
        }

        let mut backups = Vec::new();
        for (environment, stage) in &staged {
            let stable =
                repository::environment_db_path(environment.id, &environment.provider_type)?;
            let backup = stable.with_extension(format!("backup.{job_id}"));
            let previous = if stable.exists() {
                if let Err(error) = std::fs::rename(&stable, &backup) {
                    let restore_error = restore_environment_backups(&backups).err();
                    remove_staged_databases(&staged);
                    return Err(match restore_error {
                        Some(restore_error) => {
                            format!("{error}; restoring prior databases failed: {restore_error}")
                        }
                        None => error.to_string(),
                    });
                }
                Some(backup)
            } else {
                None
            };
            backups.push((stable.clone(), previous));
            if let Err(error) = std::fs::rename(stage, &stable) {
                let restore_error = restore_environment_backups(&backups).err();
                remove_staged_databases(&staged);
                return Err(match restore_error {
                    Some(restore_error) => {
                        format!("{error}; restoring prior databases failed: {restore_error}")
                    }
                    None => error.to_string(),
                });
            }
        }

        let metadata_result: Result<(), String> = async {
            let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
            match job.operation.as_str() {
                "CREATE" => {
                    sqlx::query("INSERT INTO repository_datasets(id,workspace_id,name,description) VALUES($1,$2,$3,$4)")
                        .bind(job.dataset_id)
                        .bind(job.workspace_id)
                        .bind(job.requested_name.clone())
                        .bind(job.requested_description.clone())
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                }
                "UPDATE" => {
                    sqlx::query("UPDATE repository_datasets SET description=$2 WHERE id=$1")
                        .bind(job.dataset_id)
                        .bind(job.requested_description.clone())
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                    sqlx::query("DELETE FROM repository_dataset_tables WHERE dataset_id=$1")
                        .bind(job.dataset_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                }
                "DELETE" => {
                    sqlx::query("DELETE FROM repository_datasets WHERE id=$1")
                        .bind(job.dataset_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                }
                _ => return Err("Invalid reconciliation operation".to_string()),
            }
            if job.operation != "DELETE" {
                for table_id in requested_ids {
                    sqlx::query("INSERT INTO repository_dataset_tables(dataset_id,lake_table_id) VALUES($1,$2)")
                        .bind(job.dataset_id)
                        .bind(table_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                }
            }
            sqlx::query("UPDATE dataset_reconciliation_jobs SET status='COMPLETED',completed_at=NOW(),error_message=NULL WHERE id=$1")
                .bind(job_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            tx.commit().await.map_err(|e| e.to_string())?;
            Ok(())
        }
        .await;

        if let Err(error) = metadata_result {
            let restore_error = restore_environment_backups(&backups).err();
            remove_staged_databases(&staged);
            return Err(match restore_error {
                Some(restore_error) => {
                    format!("{error}; restoring prior databases failed: {restore_error}")
                }
                None => error,
            });
        }
        for (_, backup) in backups {
            if let Some(backup) = backup {
                let _ = std::fs::remove_file(backup);
            }
        }
        let _ = workspace_lock.rollback().await;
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
    let sql = match table {
        "lake_import_jobs" => "UPDATE lake_import_jobs SET status='FAILED', error_message=$2, completed_at=NOW() WHERE id=$1 AND status <> 'COMPLETED'",
        "dataset_reconciliation_jobs" => "UPDATE dataset_reconciliation_jobs SET status='FAILED', error_message=$2, completed_at=NOW() WHERE id=$1 AND status <> 'COMPLETED'",
        _ => return Ok(()),
    };
    sqlx::query(sql)
        .bind(id)
        .bind(error)
        .execute(pool)
        .await
        .map(|_| ())
}
