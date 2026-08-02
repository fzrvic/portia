use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sqlx::{FromRow, PgPool};
use tokio::sync::{broadcast, mpsc, Semaphore};
use uuid::Uuid;

use crate::{
    models::{DataEnvironment, QueryExecution},
    services::sql_engine::{self, EngineInterrupt},
};

const QUEUE_CAPACITY: usize = 100;
const MAX_CONCURRENT_JOBS: usize = 2;

#[derive(Clone)]
pub struct JobManager {
    pool: PgPool,
    queue: mpsc::Sender<Uuid>,
    events: broadcast::Sender<QueryExecution>,
    running: Arc<Mutex<HashMap<Uuid, EngineInterrupt>>>,
}

pub enum SubmitError {
    QueueFull,
    Database(sqlx::Error),
}

#[derive(FromRow)]
struct JobInput {
    workspace_id: Uuid,
    sql_text: String,
    status: String,
    cancel_requested: bool,
    environment_provider: Option<String>,
    environment_db_path: Option<String>,
}

impl JobManager {
    pub fn new(pool: PgPool) -> Self {
        let (queue, receiver) = mpsc::channel(QUEUE_CAPACITY);
        let (events, _) = broadcast::channel(256);
        let manager = Self {
            pool,
            queue,
            events,
            running: Arc::new(Mutex::new(HashMap::new())),
        };
        manager.start_dispatcher(receiver);
        manager
    }

    fn start_dispatcher(&self, mut receiver: mpsc::Receiver<Uuid>) {
        let manager = self.clone();
        tokio::spawn(async move {
            let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_JOBS));
            while let Some(job_id) = receiver.recv().await {
                let Ok(permit) = semaphore.clone().acquire_owned().await else {
                    break;
                };
                let manager = manager.clone();
                tokio::spawn(async move {
                    manager.run(job_id).await;
                    drop(permit);
                });
            }
        });
    }

    pub async fn recover(&self) -> Result<usize, sqlx::Error> {
        sqlx::query(
            "UPDATE query_executions SET status = 'CANCELLED', completed_at = NOW(), error_message = 'Query cancelled' WHERE status IN ('QUEUED', 'RUNNING') AND cancel_requested",
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "UPDATE query_executions SET status = 'FAILED', completed_at = NOW(), error_message = 'Legacy execution cannot be resumed' WHERE status IN ('QUEUED', 'RUNNING') AND (environment_id IS NULL OR environment_provider IS NULL OR environment_db_path IS NULL)",
        )
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "UPDATE query_executions SET status = 'QUEUED', started_at = NULL, completed_at = NULL, error_message = NULL WHERE status = 'RUNNING' AND NOT cancel_requested",
        )
        .execute(&self.pool)
        .await?;
        let job_ids = sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM query_executions WHERE status = 'QUEUED' AND NOT cancel_requested ORDER BY executed_at",
        )
        .fetch_all(&self.pool)
        .await?;
        for job_id in &job_ids {
            if self.queue.send(*job_id).await.is_err() {
                break;
            }
        }
        Ok(job_ids.len())
    }

    pub async fn submit(
        &self,
        workspace_id: Uuid,
        environment: &DataEnvironment,
        sql_text: String,
        purpose: String,
    ) -> Result<QueryExecution, SubmitError> {
        let db_path = environment
            .config
            .get("db_path")
            .and_then(|value| value.as_str())
            .ok_or_else(|| {
                SubmitError::Database(sqlx::Error::Protocol(
                    "Environment database path is not configured".to_string(),
                ))
            })?;
        let job = sqlx::query_as::<_, QueryExecution>(
            "INSERT INTO query_executions (workspace_id, environment_id, environment_provider, environment_db_path, sql_text, purpose, status) VALUES ($1, $2, $3, $4, $5, $6, 'QUEUED') RETURNING *",
        )
        .bind(workspace_id)
        .bind(environment.id)
        .bind(&environment.provider_type)
        .bind(db_path)
        .bind(sql_text)
        .bind(purpose)
        .fetch_one(&self.pool)
        .await
        .map_err(SubmitError::Database)?;
        if self.queue.try_send(job.id).is_err() {
            sqlx::query("DELETE FROM query_executions WHERE id = $1")
                .bind(job.id)
                .execute(&self.pool)
                .await
                .map_err(SubmitError::Database)?;
            return Err(SubmitError::QueueFull);
        }
        self.broadcast(&job);
        Ok(job)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<QueryExecution> {
        self.events.subscribe()
    }

    pub async fn cancel(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, sqlx::Error> {
        let job = sqlx::query_as::<_, QueryExecution>(
            "UPDATE query_executions SET cancel_requested = CASE WHEN status IN ('QUEUED', 'RUNNING') THEN TRUE ELSE cancel_requested END, status = CASE WHEN status = 'QUEUED' THEN 'CANCELLED' ELSE status END, completed_at = CASE WHEN status = 'QUEUED' THEN NOW() ELSE completed_at END, error_message = CASE WHEN status = 'QUEUED' THEN 'Query cancelled' ELSE error_message END WHERE id = $1 AND workspace_id = $2 RETURNING *",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?;
        if let Ok(running) = self.running.lock() {
            if let Some(handle) = running.get(&job_id) {
                handle.interrupt();
            }
        }
        if let Some(job) = &job {
            self.broadcast(job);
        }
        Ok(job)
    }

    async fn run(&self, job_id: Uuid) {
        if let Err(error) = self.run_inner(job_id).await {
            if let Ok(Some(job)) = sqlx::query_as::<_, QueryExecution>(
                "UPDATE query_executions SET status = 'FAILED', error_message = $2, completed_at = NOW() WHERE id = $1 AND status IN ('QUEUED', 'RUNNING') RETURNING *",
            )
            .bind(job_id)
            .bind(error)
            .fetch_optional(&self.pool)
            .await
            {
                self.broadcast(&job);
            }
        }
    }

    async fn run_inner(&self, job_id: Uuid) -> Result<(), String> {
        let input = sqlx::query_as::<_, JobInput>(
            "SELECT workspace_id, sql_text, status, cancel_requested, environment_provider, environment_db_path FROM query_executions WHERE id = $1",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Query job not found".to_string())?;
        if input.status != "QUEUED" || input.cancel_requested {
            return Ok(());
        }
        let running = sqlx::query_as::<_, QueryExecution>(
            "UPDATE query_executions SET status = 'RUNNING', started_at = NOW() WHERE id = $1 AND status = 'QUEUED' AND NOT cancel_requested RETURNING *",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(running_job) = running else {
            return Ok(());
        };
        self.broadcast(&running_job);

        let provider = input
            .environment_provider
            .ok_or_else(|| "Query provider is not configured".to_string())?;
        let db_path = input
            .environment_db_path
            .ok_or_else(|| "Query database path is not configured".to_string())?;
        let handles = self.running.clone();
        let result = sql_engine::query(provider, db_path, input.sql_text, move |handle| {
            if let Ok(mut running) = handles.lock() {
                running.insert(job_id, handle);
            }
        })
        .await;
        if let Ok(mut running) = self.running.lock() {
            running.remove(&job_id);
        }

        let status = if result.error.is_some() {
            "FAILED"
        } else {
            "COMPLETED"
        };
        let result_json = result
            .error
            .is_none()
            .then(|| serde_json::to_value(&result).map_err(|error| error.to_string()))
            .transpose()?;
        let completed = sqlx::query_as::<_, QueryExecution>(
            "UPDATE query_executions SET status = CASE WHEN cancel_requested THEN 'CANCELLED' ELSE $2 END, result = CASE WHEN cancel_requested THEN NULL ELSE $3 END, execution_time_ms = $4, row_count = CASE WHEN cancel_requested THEN NULL ELSE $5 END, error_message = CASE WHEN cancel_requested THEN 'Query cancelled' ELSE $6 END, completed_at = NOW() WHERE id = $1 RETURNING *",
        )
        .bind(job_id)
        .bind(status)
        .bind(result_json)
        .bind(result.execution_time_ms)
        .bind(result.row_count as i32)
        .bind(result.error)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        self.broadcast(&completed);
        self.prune(input.workspace_id).await?;
        Ok(())
    }

    async fn prune(&self, workspace_id: Uuid) -> Result<(), String> {
        sqlx::query(
            "DELETE FROM query_executions WHERE id IN (SELECT id FROM query_executions WHERE workspace_id = $1 AND status IN ('COMPLETED', 'FAILED', 'CANCELLED') ORDER BY executed_at DESC OFFSET 100)",
        )
        .bind(workspace_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn broadcast(&self, job: &QueryExecution) {
        if job.purpose == "EDITOR" {
            let _ = self.events.send(job.clone());
        }
    }
}

pub async fn list(pool: &PgPool, workspace_id: Uuid) -> Result<Vec<QueryExecution>, sqlx::Error> {
    sqlx::query_as::<_, QueryExecution>(
        "SELECT * FROM query_executions WHERE workspace_id = $1 AND purpose = 'EDITOR' ORDER BY executed_at DESC LIMIT 50",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

pub async fn get(
    pool: &PgPool,
    workspace_id: Uuid,
    job_id: Uuid,
) -> Result<Option<QueryExecution>, sqlx::Error> {
    sqlx::query_as::<_, QueryExecution>(
        "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2",
    )
    .bind(job_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

pub async fn result(
    pool: &PgPool,
    workspace_id: Uuid,
    job_id: Uuid,
) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT status, result, error_message FROM query_executions WHERE id = $1 AND workspace_id = $2",
    )
    .bind(job_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}
