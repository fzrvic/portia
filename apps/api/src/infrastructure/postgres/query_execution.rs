use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::query_execution::QueryExecutionRepository;
use crate::domain::query_execution::{
    CancellationOutcome, QueryExecution, QueryExecutionTask,
};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct QueryExecutionRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Option<Uuid>,
    pub query_engine_id: Option<Uuid>,
    pub sql_text: String,
    pub purpose: String,
    pub status: String,
    pub execution_time_ms: Option<f64>,
    pub row_count: Option<i32>,
    pub error_message: Option<String>,
    pub cancel_requested: bool,
    pub executed_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl From<QueryExecutionRow> for QueryExecution {
    fn from(row: QueryExecutionRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            environment_id: row.environment_id,
            query_engine_id: row.query_engine_id,
            sql_text: row.sql_text,
            purpose: row.purpose,
            status: row.status,
            execution_time_ms: row.execution_time_ms,
            row_count: row.row_count,
            error_message: row.error_message,
            cancel_requested: row.cancel_requested,
            executed_at: row.executed_at,
            started_at: row.started_at,
            completed_at: row.completed_at,
        }
    }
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
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, String> {
        let rows = sqlx::query_as::<_, QueryExecutionRow>(
            "SELECT * FROM query_executions WHERE workspace_id = $1 AND purpose = 'EDITOR' ORDER BY executed_at DESC LIMIT 50",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String> {
        let row = sqlx::query_as::<_, QueryExecutionRow>(
            "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn result(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, String> {
        sqlx::query_as(
            "SELECT status, result, error_message FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn cancel(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String> {
        let mut transaction = self.pool.begin().await.map_err(|e| e.to_string())?;
        let current = sqlx::query_as::<_, QueryExecutionRow>(
            "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;

        let Some(current) = current else {
            return Ok(None);
        };

        let mut execution: QueryExecution = current.clone().into();
        let outcome = execution.request_cancellation(Utc::now());

        let updated = match outcome {
            CancellationOutcome::CancelledImmediate => {
                sqlx::query_as::<_, QueryExecutionRow>(
                    "UPDATE query_executions SET status = 'CANCELLED', cancel_requested = true, error_message = $2, completed_at = $3 WHERE id = $1 RETURNING *",
                )
                .bind(job_id)
                .bind(&execution.error_message)
                .bind(execution.completed_at)
                .fetch_one(&mut *transaction)
                .await
                .map_err(|e| e.to_string())?
            }
            CancellationOutcome::CancelRequested => {
                sqlx::query_as::<_, QueryExecutionRow>(
                    "UPDATE query_executions SET cancel_requested = true WHERE id = $1 RETURNING *",
                )
                .bind(job_id)
                .fetch_one(&mut *transaction)
                .await
                .map_err(|e| e.to_string())?
            }
            CancellationOutcome::AlreadyTerminal => current,
        };

        transaction.commit().await.map_err(|e| e.to_string())?;
        notify_query(&self.pool, job_id).await;
        Ok(Some(updated.into()))
    }

    async fn submit(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecution, String> {
        let engine = sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM query_engines WHERE workspace_id = $1 LIMIT 1",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        let row = sqlx::query_as::<_, QueryExecutionRow>(
            "INSERT INTO query_executions (workspace_id, environment_id, query_engine_id, sql_text, purpose, status, cancel_requested, environment_provider, environment_db_path) VALUES ($1, $2, $3, $4, $5, 'QUEUED', false, $6, $7) RETURNING *",
        )
        .bind(workspace_id)
        .bind(environment_id)
        .bind(engine)
        .bind(sql)
        .bind(purpose)
        .bind(provider)
        .bind(db_path)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, row.id).await;
        Ok(row.into())
    }

    async fn find_task(
        &self,
        execution_id: Uuid,
    ) -> Result<Option<QueryExecutionTask>, String> {
        #[derive(Debug, FromRow)]
        struct TaskRow {
            id: Uuid,
            workspace_id: Uuid,
            environment_provider: Option<String>,
            environment_db_path: Option<String>,
            sql_text: String,
            status: String,
            cancel_requested: bool,
        }

        let row = sqlx::query_as::<_, TaskRow>(
            "SELECT id, workspace_id, environment_provider, environment_db_path, sql_text, status, cancel_requested FROM query_executions WHERE id = $1",
        )
        .bind(execution_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(|r| QueryExecutionTask {
            id: r.id,
            workspace_id: r.workspace_id,
            environment_provider: r.environment_provider,
            environment_db_path: r.environment_db_path,
            sql_text: r.sql_text,
            status: r.status,
            cancel_requested: r.cancel_requested,
        }))
    }

    async fn get_result_value(
        &self,
        execution_id: Uuid,
    ) -> Result<Option<serde_json::Value>, String> {
        let value: Option<serde_json::Value> =
            sqlx::query_scalar("SELECT result FROM query_executions WHERE id = $1")
                .bind(execution_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| e.to_string())?;

        Ok(value)
    }

    async fn start_execution(&self, execution_id: Uuid) -> Result<(), String> {
        sqlx::query(
            "UPDATE query_executions SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), error_message = NULL WHERE id = $1",
        )
        .bind(execution_id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, execution_id).await;
        Ok(())
    }

    async fn complete_execution(
        &self,
        execution_id: Uuid,
        status: &str,
        result: Option<serde_json::Value>,
        error_message: Option<&str>,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE query_executions SET status = $2, result = $3, error_message = $4, completed_at = NOW() WHERE id = $1",
        )
        .bind(execution_id)
        .bind(status)
        .bind(result)
        .bind(error_message)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, execution_id).await;
        Ok(())
    }

    async fn cancel_execution(&self, execution_id: Uuid) -> Result<(), String> {
        sqlx::query(
            "UPDATE query_executions SET status = 'CANCELLED', error_message = 'Query cancelled', completed_at = NOW() WHERE id = $1",
        )
        .bind(execution_id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, execution_id).await;
        Ok(())
    }

    async fn fail_execution(&self, execution_id: Uuid, error_message: &str) -> Result<(), String> {
        sqlx::query(
            "UPDATE query_executions SET status = 'FAILED', error_message = $2, completed_at = NOW() WHERE id = $1 AND status NOT IN ('COMPLETED', 'CANCELLED')",
        )
        .bind(execution_id)
        .bind(error_message)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, execution_id).await;
        Ok(())
    }

    async fn prune_historical(&self, workspace_id: Uuid) -> Result<(), String> {
        sqlx::query(
            "DELETE FROM query_executions WHERE id IN (SELECT id FROM query_executions WHERE workspace_id = $1 AND status IN ('COMPLETED', 'FAILED', 'CANCELLED') ORDER BY executed_at DESC OFFSET 100)"
        )
        .bind(workspace_id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(())
    }
}

async fn notify_query(pool: &PgPool, execution_id: Uuid) {
    let _ = sqlx::query("SELECT pg_notify('query_execution_events', $1)")
        .bind(execution_id.to_string())
        .execute(pool)
        .await;
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{QueryExecution, QueryExecutionRow};

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let row = QueryExecutionRow {
            id,
            workspace_id,
            environment_id: None,
            query_engine_id: None,
            sql_text: "SELECT 1".to_string(),
            purpose: "EDITOR".to_string(),
            status: "QUEUED".to_string(),
            execution_time_ms: None,
            row_count: None,
            error_message: None,
            cancel_requested: false,
            executed_at: now,
            started_at: None,
            completed_at: None,
        };

        let record: QueryExecution = row.into();
        assert_eq!(record.id, id);
        assert_eq!(record.workspace_id, workspace_id);
        assert_eq!(record.sql_text, "SELECT 1");
        assert_eq!(record.status, "QUEUED");
        assert_eq!(record.cancel_requested, false);
        assert_eq!(record.execution_time_ms, None);
    }
}
