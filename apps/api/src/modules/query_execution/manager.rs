use sqlx::PgPool;
use tokio::sync::broadcast;

use crate::modules::query_execution::QueryExecution as QueryExecutionRecord;

pub type QueryExecution = QueryExecutionRecord;

#[derive(Clone)]
pub struct QueryJobManager {
    pub(super) pool: PgPool,
    pub(super) events: broadcast::Sender<QueryExecutionRecord>,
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

impl QueryJobManager {
    pub fn new(pool: PgPool) -> Self {
        let (events, _) = broadcast::channel(256);
        let manager = Self { pool, events };
        manager.start_event_listener();
        manager
    }

    pub async fn recover(&self) -> Result<usize, sqlx::Error> {
        Ok(0)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<QueryExecutionRecord> {
        self.events.subscribe()
    }

    pub(super) fn broadcast(&self, job: &QueryExecutionRecord) {
        if job.purpose == "EDITOR" {
            let _ = self.events.send(job.clone());
        }
    }
}
