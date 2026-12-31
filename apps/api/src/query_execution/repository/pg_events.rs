use sqlx::PgPool;
use uuid::Uuid;

use crate::query_execution::repository::QueryExecutionRow;
use crate::query_execution::QueryExecution as QueryExecutionRecord;

use super::super::manager::QueryJobManager;
impl QueryJobManager {
    pub(crate) async fn cancel_and_signal(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
        canceller: &dyn crate::temporal::workflow_execution::WorkflowCanceller,
    ) -> Result<Option<QueryExecutionRecord>, sqlx::Error> {
        let job = self.cancel(workspace_id, job_id).await?;
        if job.as_ref().is_some_and(|job| job.cancel_requested) {
            let kind = crate::temporal::task_identity::DurableTaskKind::QueryExecution;
            let workflow_id = kind.format_workflow_id(job_id);
            if let Err(error) = canceller.cancel_workflow(&workflow_id).await {
                tracing::debug!(%job_id, %error, "Query cancellation recorded before Temporal signal");
            }
        }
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
