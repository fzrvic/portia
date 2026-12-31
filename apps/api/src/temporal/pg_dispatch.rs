use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::temporal::{
    routing::{DispatchOrchestrator, WorkflowRoute},
    status::DispatchStatus,
    task_dispatch::{WorkflowDispatchEnvelope, WorkflowDispatchOutboxRepository},
    task_identity::DurableTaskKind,
};

#[derive(Debug, Clone, FromRow)]
pub struct WorkflowDispatchOutboxRow {
    pub id: Uuid,
    pub task_kind: String,
    pub task_id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub schema_version: i32,
    pub orchestrator: String,
    pub task_queue: String,
    pub command_payload: serde_json::Value,
    pub status: String,
    pub attempt: i32,
    pub next_attempt_at: DateTime<Utc>,
    pub leased_until: Option<DateTime<Utc>>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl TryFrom<WorkflowDispatchOutboxRow> for WorkflowDispatchEnvelope {
    type Error = String;

    fn try_from(row: WorkflowDispatchOutboxRow) -> Result<Self, Self::Error> {
        let task_kind: DurableTaskKind = row.task_kind.parse()?;
        let status: DispatchStatus = row.status.parse()?;
        let orchestrator: DispatchOrchestrator = row.orchestrator.parse()?;
        let route = WorkflowRoute::new(orchestrator, row.task_queue)?;

        Ok(Self {
            id: row.id,
            task_kind,
            task_id: row.task_id,
            workspace_id: row.workspace_id,
            workflow_id: row.workflow_id,
            schema_version: row.schema_version,
            orchestrator: route.orchestrator,
            task_queue: route.task_queue,
            command_payload: row.command_payload,
            status,
            attempt: row.attempt,
            next_attempt_at: row.next_attempt_at,
            leased_until: row.leased_until,
            error_message: row.error_message,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

#[derive(Clone)]
pub struct PostgresWorkflowDispatchOutboxRepository {
    pool: PgPool,
}

impl PostgresWorkflowDispatchOutboxRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub(crate) async fn enqueue_conn(
        conn: &mut sqlx::PgConnection,
        envelope: &WorkflowDispatchEnvelope,
    ) -> Result<(), String> {
        let route = WorkflowRoute::new(envelope.orchestrator, envelope.task_queue.clone())?;
        sqlx::query(
            r#"
            INSERT INTO workflow_dispatch_outbox (
                id, task_kind, task_id, workspace_id, workflow_id,
                schema_version, orchestrator, task_queue, command_payload, status, attempt,
                next_attempt_at, leased_until, error_message, created_at, updated_at
            ) VALUES (
                $1, $2, $3, $4, $5,
                $6, $7, $8, $9, $10, $11,
                $12, $13, $14, $15, $16
            )
            ON CONFLICT (task_kind, task_id) DO NOTHING
            "#,
        )
        .bind(envelope.id)
        .bind(envelope.task_kind.as_str())
        .bind(envelope.task_id)
        .bind(envelope.workspace_id)
        .bind(&envelope.workflow_id)
        .bind(envelope.schema_version)
        .bind(route.orchestrator.as_str())
        .bind(&route.task_queue)
        .bind(&envelope.command_payload)
        .bind(envelope.status.as_str())
        .bind(envelope.attempt)
        .bind(envelope.next_attempt_at)
        .bind(envelope.leased_until)
        .bind(&envelope.error_message)
        .bind(envelope.created_at)
        .bind(envelope.updated_at)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("Failed to enqueue workflow dispatch outbox: {e}"))?;

        Ok(())
    }

    pub(crate) async fn exists_for_task_conn(
        conn: &mut sqlx::PgConnection,
        kind: DurableTaskKind,
        task_id: Uuid,
    ) -> Result<bool, String> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM workflow_dispatch_outbox WHERE task_kind = $1 AND task_id = $2)",
        )
        .bind(kind.as_str())
        .bind(task_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| format!("Failed to check workflow dispatch outbox row: {e}"))
    }
}

#[async_trait::async_trait]
impl WorkflowDispatchOutboxRepository for PostgresWorkflowDispatchOutboxRepository {
    async fn enqueue(&self, envelope: &WorkflowDispatchEnvelope) -> Result<(), String> {
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|e| format!("Database connection error: {e}"))?;
        Self::enqueue_conn(&mut conn, envelope).await
    }

    async fn lease_batch(
        &self,
        orchestrator: DispatchOrchestrator,
        task_queue: &str,
        limit: i64,
        lease_duration_secs: i64,
    ) -> Result<Vec<WorkflowDispatchEnvelope>, String> {
        let route = WorkflowRoute::new(orchestrator, task_queue)?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("Failed to begin transaction: {e}"))?;

        let rows: Vec<WorkflowDispatchOutboxRow> = sqlx::query_as(
            r#"
            WITH claimed AS (
                SELECT id
                FROM workflow_dispatch_outbox
                WHERE orchestrator = $1
                  AND task_queue = $2
                  AND status IN ('PENDING', 'LEASED')
                  AND next_attempt_at <= NOW()
                  AND (leased_until IS NULL OR leased_until < NOW())
                ORDER BY next_attempt_at ASC, created_at ASC
                LIMIT $3
                FOR UPDATE SKIP LOCKED
            )
            UPDATE workflow_dispatch_outbox box
            SET status = 'LEASED',
                leased_until = NOW() + ($4 || ' seconds')::INTERVAL,
                attempt = box.attempt + 1,
                updated_at = NOW()
            FROM claimed
            WHERE box.id = claimed.id
            RETURNING box.*
            "#,
        )
        .bind(route.orchestrator.as_str())
        .bind(&route.task_queue)
        .bind(limit)
        .bind(lease_duration_secs)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| format!("Failed to lease pending outbox rows: {e}"))?;

        tx.commit()
            .await
            .map_err(|e| format!("Failed to commit lease batch transaction: {e}"))?;

        let mut envelopes: Vec<WorkflowDispatchEnvelope> =
            rows.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?;
        envelopes.sort_by_key(|env| (env.next_attempt_at, env.created_at));
        Ok(envelopes)
    }

    async fn acknowledge(&self, id: Uuid, attempt: i32) -> Result<(), String> {
        sqlx::query(
            r#"
            UPDATE workflow_dispatch_outbox
            SET status = 'ACKNOWLEDGED',
                leased_until = NULL,
                updated_at = NOW()
            WHERE id = $1 AND attempt = $2 AND status = 'LEASED'
              AND leased_until > clock_timestamp() AND lease_owner IS NULL
            "#,
        )
        .bind(id)
        .bind(attempt)
        .execute(&self.pool)
        .await
        .map_err(|e| format!("Failed to acknowledge outbox item {id}: {e}"))?;

        Ok(())
    }

    async fn record_retry(
        &self,
        id: Uuid,
        attempt: i32,
        error: &str,
        next_attempt_at: DateTime<Utc>,
    ) -> Result<(), String> {
        sqlx::query(
            r#"
            UPDATE workflow_dispatch_outbox
            SET status = 'PENDING',
                error_message = $3,
                next_attempt_at = $4,
                leased_until = NULL,
                updated_at = NOW()
            WHERE id = $1 AND attempt = $2 AND status = 'LEASED'
              AND leased_until > clock_timestamp() AND lease_owner IS NULL
            "#,
        )
        .bind(id)
        .bind(attempt)
        .bind(error)
        .bind(next_attempt_at)
        .execute(&self.pool)
        .await
        .map_err(|e| format!("Failed to record retry for outbox item {id}: {e}"))?;

        Ok(())
    }

    async fn fail(&self, id: Uuid, attempt: i32, error: &str) -> Result<(), String> {
        sqlx::query(
            r#"
            UPDATE workflow_dispatch_outbox
            SET status = 'FAILED',
                error_message = $3,
                leased_until = NULL,
                updated_at = NOW()
            WHERE id = $1 AND attempt = $2 AND status = 'LEASED'
              AND leased_until > clock_timestamp() AND lease_owner IS NULL
            "#,
        )
        .bind(id)
        .bind(attempt)
        .bind(error)
        .execute(&self.pool)
        .await
        .map_err(|e| format!("Failed to fail outbox item {id}: {e}"))?;

        Ok(())
    }

    async fn find_by_task(
        &self,
        kind: DurableTaskKind,
        task_id: Uuid,
    ) -> Result<Option<WorkflowDispatchEnvelope>, String> {
        let row: Option<WorkflowDispatchOutboxRow> = sqlx::query_as(
            r#"
            SELECT * FROM workflow_dispatch_outbox
            WHERE task_kind = $1 AND task_id = $2
            "#,
        )
        .bind(kind.as_str())
        .bind(task_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| format!("Failed to find outbox item by task: {e}"))?;

        row.map(TryInto::try_into).transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_row(orchestrator: &str, task_queue: &str) -> WorkflowDispatchOutboxRow {
        WorkflowDispatchOutboxRow {
            id: Uuid::new_v4(),
            task_kind: "query_execution".into(),
            task_id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            workflow_id: "query-execution-123".into(),
            schema_version: 1,
            orchestrator: orchestrator.into(),
            task_queue: task_queue.into(),
            command_payload: serde_json::json!({"sql": "select 1"}),
            status: "PENDING".into(),
            attempt: 0,
            next_attempt_at: Utc::now(),
            leased_until: None,
            error_message: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn test_row_conversion_to_envelope() {
        let rust_envelope: WorkflowDispatchEnvelope =
            make_row("rust", "portia-jobs").try_into().unwrap();
        assert_eq!(rust_envelope.task_kind, DurableTaskKind::QueryExecution);
        assert_eq!(rust_envelope.status, DispatchStatus::Pending);
        assert_eq!(rust_envelope.orchestrator, DispatchOrchestrator::Rust);
        assert_eq!(rust_envelope.task_queue, "portia-jobs");

        let python_envelope: WorkflowDispatchEnvelope = make_row("python", "portia-jobs-py-v1")
            .try_into()
            .unwrap();
        assert_eq!(python_envelope.orchestrator, DispatchOrchestrator::Python);
        assert_eq!(python_envelope.task_queue, "portia-jobs-py-v1");

        assert!(WorkflowDispatchEnvelope::try_from(make_row("python", "portia-jobs")).is_err());
        assert!(WorkflowDispatchEnvelope::try_from(make_row("rust", "portia-jobs-py-v1")).is_err());
        assert!(WorkflowDispatchEnvelope::try_from(make_row("unknown", "portia-jobs")).is_err());
    }
}
