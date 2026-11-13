use sqlx::PgPool;
use uuid::Uuid;

use crate::modules::query_execution::repository::QueryExecutionRow;
use crate::modules::{
    environments::DataEnvironment, query_execution::QueryExecution as QueryExecutionRecord,
};

use super::super::manager::{QueryJobManager, SubmitError};
impl QueryJobManager {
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
}
pub(crate) async fn notification_record(
    pool: &PgPool,
    id: Uuid,
) -> Result<Option<QueryExecutionRecord>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM query_executions WHERE id=$1")
        .bind(id)
        .fetch_optional(pool)
        .await
}
