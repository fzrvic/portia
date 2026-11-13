use sqlx::postgres::PgListener;
use uuid::Uuid;

use crate::modules::query_execution::QueryExecution as QueryExecutionRecord;

use super::manager::QueryJobManager;
impl QueryJobManager {
    pub(super) fn start_event_listener(&self) {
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
                    if let Ok(Some(row)) =
                        super::repository::pg_events::notification_record(&pool, job_id).await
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
}
