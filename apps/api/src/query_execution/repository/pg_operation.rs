use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::pg_execution::notify_query;
use crate::query_execution::model::{QueryEngineError, QueryOutput};
use crate::temporal::task_identity::DurableTaskKind;

const LEASE_SECONDS: i32 = 8;

/// The query execution ID is also the private operation ID. The existing query
/// record is the sole durable source of outcome for both surfaces.
#[derive(Clone)]
pub(crate) struct PostgresQueryOperationRepository {
    pool: PgPool,
}

#[derive(FromRow)]
pub(crate) struct OperationRow {
    pub status: String,
    pub result: Option<serde_json::Value>,
    pub error_message: Option<String>,
    pub error_time_ms: Option<f64>,
    pub heartbeat_at: Option<DateTime<Utc>>,
    pub lease_active: bool,
    pub command: serde_json::Value,
    pub command_version: i32,
}

impl PostgresQueryOperationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn find(
        &self,
        workspace: Uuid,
        operation: Uuid,
    ) -> Result<Option<OperationRow>, sqlx::Error> {
        let kind = DurableTaskKind::QueryExecution;
        sqlx::query_as(
            "SELECT q.status, q.result, q.error_message,
                    q.operation_heartbeat_at AS heartbeat_at,
                    q.operation_error_time_ms AS error_time_ms,
                    COALESCE(q.operation_lease_until > clock_timestamp(), false) AS lease_active,
                    d.command_payload AS command, d.schema_version AS command_version
             FROM query_executions q
             JOIN workflow_dispatch_outbox d ON d.task_id = q.id AND d.workspace_id = q.workspace_id
             WHERE q.id = $1 AND q.workspace_id = $2 AND d.task_kind = $3
               AND d.workflow_id = $4 AND d.orchestrator = 'python'",
        )
        .bind(operation)
        .bind(workspace)
        .bind(kind.as_str())
        .bind(kind.format_workflow_id(operation))
        .fetch_optional(&self.pool)
        .await
    }

    /// Claims a fresh or abandoned operation. The UUID authorizes only this
    /// attempt and is never sent to the caller.
    pub async fn claim(
        &self,
        workspace: Uuid,
        operation: Uuid,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        let attempt = Uuid::new_v4();
        let claimed = sqlx::query(
            "UPDATE query_executions
             SET status = 'RUNNING', started_at = COALESCE(started_at, clock_timestamp()),
                 operation_attempt = $3, operation_heartbeat_at = clock_timestamp(),
                 operation_lease_until = clock_timestamp() + $4::int * interval '1 second'
             WHERE id = $1 AND workspace_id = $2 AND status IN ('QUEUED', 'RUNNING')
               AND NOT cancel_requested
               AND (operation_lease_until IS NULL OR operation_lease_until <= clock_timestamp())",
        )
        .bind(operation)
        .bind(workspace)
        .bind(attempt)
        .bind(LEASE_SECONDS)
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1;
        if claimed {
            notify_query(&self.pool, operation).await;
        }
        Ok(claimed.then_some(attempt))
    }

    pub async fn renew(&self, operation: Uuid, attempt: Uuid) -> Result<bool, sqlx::Error> {
        let updated = sqlx::query(
            "UPDATE query_executions
             SET operation_heartbeat_at = clock_timestamp(),
                 operation_lease_until = clock_timestamp() + $3::int * interval '1 second'
             WHERE id = $1 AND operation_attempt = $2
               AND status = 'RUNNING' AND NOT cancel_requested
               AND operation_lease_until > clock_timestamp()",
        )
        .bind(operation)
        .bind(attempt)
        .bind(LEASE_SECONDS)
        .execute(&self.pool)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    pub async fn finish(
        &self,
        operation: Uuid,
        attempt: Uuid,
        output: Result<QueryOutput, QueryEngineError>,
    ) -> Result<bool, sqlx::Error> {
        let (status, result, error) = match output {
            Ok(result) => ("COMPLETED", Some(sqlx::types::Json(result)), None),
            Err(error) => ("FAILED", None, Some(error)),
        };
        let updated = sqlx::query(
            "UPDATE query_executions
             SET status = CASE WHEN cancel_requested THEN 'CANCELLED' ELSE $3 END,
                 result = CASE WHEN cancel_requested THEN NULL ELSE $4::jsonb END,
                 error_message = CASE WHEN cancel_requested THEN 'Query cancelled' ELSE $5 END,
                 operation_error_time_ms = CASE WHEN cancel_requested THEN NULL ELSE $6::double precision END,
                 completed_at = clock_timestamp(), operation_attempt = NULL, operation_lease_until = NULL
             WHERE id = $1 AND operation_attempt = $2 AND status = 'RUNNING'
               AND operation_lease_until > clock_timestamp()",
        )
        .bind(operation)
        .bind(attempt)
        .bind(status)
        .bind(result)
        .bind(error.as_ref().map(|error| &error.message))
        .bind(error.as_ref().map(|error| error.execution_time_ms))
        .execute(&self.pool)
        .await?;
        let committed = updated.rows_affected() == 1;
        if committed {
            notify_query(&self.pool, operation).await;
        }
        Ok(committed)
    }

    /// Explicit cancellation fences a live attempt immediately. Public
    /// cancellation is also settled here when its former worker has vanished.
    pub async fn cancel(
        &self,
        workspace: Uuid,
        operation: Uuid,
        only_if_requested: bool,
    ) -> Result<(), sqlx::Error> {
        let updated = sqlx::query(
            "UPDATE query_executions
             SET status = 'CANCELLED', cancel_requested = true, error_message = 'Query cancelled',
                 completed_at = clock_timestamp(), operation_attempt = NULL, operation_lease_until = NULL
             WHERE id = $1 AND workspace_id = $2 AND status IN ('QUEUED', 'RUNNING')
               AND (NOT $3 OR cancel_requested)",
        )
        .bind(operation)
        .bind(workspace)
        .bind(only_if_requested)
        .execute(&self.pool)
        .await?;
        if updated.rows_affected() == 1 {
            notify_query(&self.pool, operation).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query_execution::model::QueryEngineError;

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "requires PostgreSQL with permission to create an isolated test database"]
    async fn expired_attempt_cannot_renew_or_publish(pool: PgPool) -> sqlx::Result<()> {
        let workspace = Uuid::new_v4();
        let operation = Uuid::new_v4();
        sqlx::query(
            "WITH added_user AS (
                INSERT INTO users (email, name) VALUES ('operations-test@example.com', 'test')
                RETURNING id
             )
             INSERT INTO workspaces (id, user_id, name, slug)
             SELECT $1, id, 'operations test', 'operations-test' FROM added_user",
        )
        .bind(workspace)
        .execute(&pool)
        .await?;
        sqlx::query(
            "INSERT INTO query_executions (id, workspace_id, sql_text, status)
             VALUES ($1, $2, 'SELECT 1', 'QUEUED')",
        )
        .bind(operation)
        .bind(workspace)
        .execute(&pool)
        .await?;

        let repository = PostgresQueryOperationRepository::new(pool.clone());
        let original = repository.claim(workspace, operation).await?.unwrap();
        assert!(repository.claim(workspace, operation).await?.is_none());

        sqlx::query(
            "UPDATE query_executions SET operation_lease_until = NOW() - INTERVAL '1 second'
             WHERE id = $1",
        )
        .bind(operation)
        .execute(&pool)
        .await?;
        assert!(!repository.renew(operation, original).await?);
        assert!(
            !repository
                .finish(
                    operation,
                    original,
                    Err(QueryEngineError::new("expired attempt", 1.0)),
                )
                .await?
        );
        let replacement = repository.claim(workspace, operation).await?.unwrap();
        assert_ne!(original, replacement);

        let old_result = Ok(QueryOutput {
            columns: vec!["stale".into()],
            rows: vec![],
            row_count: 0,
            execution_time_ms: 1.0,
            truncated: false,
        });
        assert!(!repository.finish(operation, original, old_result).await?);
        assert!(
            repository
                .finish(
                    operation,
                    replacement,
                    Err(QueryEngineError::new("replacement outcome", 3.0)),
                )
                .await?
        );
        let persisted: (String, Option<serde_json::Value>, String, f64) = sqlx::query_as(
            "SELECT status, result, error_message, operation_error_time_ms
             FROM query_executions WHERE id = $1",
        )
        .bind(operation)
        .fetch_one(&pool)
        .await?;
        assert_eq!(
            persisted,
            ("FAILED".into(), None, "replacement outcome".into(), 3.0)
        );
        Ok(())
    }
}
