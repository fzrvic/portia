use sqlx::{postgres::PgListener, PgPool};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::modules::query_execution::repository::QueryExecutionRow;
use crate::application::ports::{
    environment::DataEnvironmentRecord as DataEnvironment, query_execution::QueryExecutionRecord,
};

pub type QueryExecution = QueryExecutionRecord;

#[derive(Clone)]
pub struct JobManager {
    pool: PgPool,
    events: broadcast::Sender<QueryExecutionRecord>,
}

#[derive(Debug)]
pub enum SubmitError {
    Database(sqlx::Error),
}

impl std::fmt::Display for SubmitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(e) => write!(f, "Database error: {e}"),
        }
    }
}

impl std::error::Error for SubmitError {}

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
                    if let Ok(Some(row)) = sqlx::query_as::<_, QueryExecutionRow>(
                        "SELECT * FROM query_executions WHERE id=$1",
                    )
                    .bind(job_id)
                    .fetch_optional(&pool)
                    .await
                    {
                        let job: QueryExecutionRecord = row.into();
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
    ) -> Result<QueryExecutionRecord, SubmitError> {
        let db_path = environment
            .config
            .get("db_path")
            .and_then(|value| value.as_str())
            .ok_or_else(|| {
                SubmitError::Database(sqlx::Error::Protocol(
                    "Environment database path is not configured".to_string(),
                ))
            })?;
        let row = sqlx::query_as::<_, QueryExecutionRow>(
            "INSERT INTO query_executions (workspace_id, environment_id, environment_provider, environment_db_path, sql_text, purpose, status) VALUES ($1, $2, $3, $4, $5, $6, 'QUEUED') RETURNING *",
        )
        .bind(workspace_id)
        .bind(environment.id)
        .bind(environment.provider_type.as_str())
        .bind(db_path)
        .bind(sql_text)
        .bind(purpose)
        .fetch_one(&self.pool)
        .await
        .map_err(SubmitError::Database)?;
        let job: QueryExecutionRecord = row.into();
        self.broadcast(&job);
        Ok(job)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<QueryExecutionRecord> {
        self.events.subscribe()
    }

    pub async fn cancel(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecutionRecord>, sqlx::Error> {
        let row = sqlx::query_as::<_, QueryExecutionRow>(
            "UPDATE query_executions SET cancel_requested = CASE WHEN status IN ('QUEUED', 'RUNNING') THEN TRUE ELSE cancel_requested END, status = CASE WHEN status = 'QUEUED' THEN 'CANCELLED' ELSE status END, completed_at = CASE WHEN status = 'QUEUED' THEN NOW() ELSE completed_at END, error_message = CASE WHEN status = 'QUEUED' THEN 'Query cancelled' ELSE error_message END WHERE id = $1 AND workspace_id = $2 RETURNING *",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?;
        let job: Option<QueryExecutionRecord> = row.map(Into::into);
        if let Some(job) = &job {
            self.broadcast(job);
        }
        Ok(job)
    }

    fn broadcast(&self, job: &QueryExecutionRecord) {
        if job.purpose == "EDITOR" {
            let _ = self.events.send(job.clone());
        }
    }
}
