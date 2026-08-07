use sqlx::{postgres::PgListener, PgPool};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::models::{DataEnvironment, QueryExecution};

#[derive(Clone)]
pub struct JobManager {
    pool: PgPool,
    events: broadcast::Sender<QueryExecution>,
}

pub enum SubmitError {
    Database(sqlx::Error),
}

impl JobManager {
    pub fn new(pool: PgPool) -> Self {
        let (events, _) = broadcast::channel(256);
        let manager = Self { pool, events };
        manager.start_event_listener();
        manager
    }

    fn start_event_listener(&self) {
        let pool = self.pool.clone();
        let events = self.events.clone();
        tokio::spawn(async move {
            loop {
                let mut listener = match PgListener::connect_with(&pool).await {
                    Ok(listener) => listener,
                    Err(error) => {
                        tracing::warn!(%error, "query event listener could not connect");
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                        continue;
                    }
                };
                if let Err(error) = listener.listen("query_execution_events").await {
                    tracing::warn!(%error, "query event listener could not subscribe");
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    continue;
                }
                loop {
                    let notification = match listener.recv().await {
                        Ok(notification) => notification,
                        Err(error) => {
                            tracing::warn!(%error, "query event listener disconnected");
                            break;
                        }
                    };
                    let Ok(job_id) = Uuid::parse_str(notification.payload()) else {
                        continue;
                    };
                    if let Ok(Some(job)) = sqlx::query_as::<_, QueryExecution>(
                        "SELECT * FROM query_executions WHERE id=$1",
                    )
                    .bind(job_id)
                    .fetch_optional(&pool)
                    .await
                    {
                        if job.purpose == "EDITOR" {
                            let _ = events.send(job);
                        }
                    }
                }
            }
        });
    }

    pub async fn recover(&self) -> Result<usize, sqlx::Error> {
        Ok(0)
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
        if let Some(job) = &job {
            self.broadcast(job);
        }
        Ok(job)
    }

    fn broadcast(&self, job: &QueryExecution) {
        if job.purpose == "EDITOR" {
            let _ = self.events.send(job.clone());
        }
    }
}

#[async_trait::async_trait]
pub trait QueryExecutionRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, sqlx::Error>;
    async fn get(&self, workspace_id: Uuid, job_id: Uuid) -> Result<Option<QueryExecution>, sqlx::Error>;
    async fn result(&self, workspace_id: Uuid, job_id: Uuid) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, sqlx::Error>;
}

#[derive(Clone)]
pub struct PostgresQueryExecutionRepository {
    pool: PgPool,
}

impl PostgresQueryExecutionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl QueryExecutionRepository for PostgresQueryExecutionRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, sqlx::Error> {
        sqlx::query_as::<_, QueryExecution>(
            "SELECT * FROM query_executions WHERE workspace_id = $1 AND purpose = 'EDITOR' ORDER BY executed_at DESC LIMIT 50",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
    }

    async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, sqlx::Error> {
        sqlx::query_as::<_, QueryExecution>(
            "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn result(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, sqlx::Error> {
        sqlx::query_as(
            "SELECT status, result, error_message FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
    }
}
