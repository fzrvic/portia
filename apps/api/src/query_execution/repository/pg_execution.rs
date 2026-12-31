use std::sync::Arc;

use super::super::model::CancellationOutcome;
use super::super::model::QueryExecution;
use super::super::model::QueryExecutionTask;
use super::*;
use crate::temporal::{
    commands::QueryExecutionCommand,
    pg_dispatch::PostgresWorkflowDispatchOutboxRepository,
    routing::{WorkflowRouter, WorkflowRoutingPolicy},
    task_dispatch::WorkflowDispatchEnvelope,
    task_identity::DurableTaskKind,
};
use chrono::Utc;
use sqlx::FromRow;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Clone)]
pub struct PostgresQueryExecutionRepository {
    pool: PgPool,
    router: Arc<dyn WorkflowRouter>,
}

impl PostgresQueryExecutionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self::with_router(pool, Arc::new(WorkflowRoutingPolicy::rust_only()))
    }

    pub fn with_router(pool: PgPool, router: Arc<dyn WorkflowRouter>) -> Self {
        Self { pool, router }
    }

    pub(crate) async fn pending_rust_cancellations(&self) -> Result<Vec<Uuid>, String> {
        sqlx::query_scalar(
            "SELECT q.id FROM query_executions q
             WHERE q.status = 'RUNNING' AND q.cancel_requested
               AND NOT EXISTS (
                   SELECT 1 FROM workflow_dispatch_outbox d
                   WHERE d.task_kind = 'query_execution' AND d.task_id = q.id
                     AND d.workspace_id = q.workspace_id AND d.orchestrator = 'python'
               )
             ORDER BY q.executed_at, q.id
             LIMIT 50",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }
}

#[async_trait::async_trait]
impl QueryExecutionRepository for PostgresQueryExecutionRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, String> {
        sqlx::query_as::<_, QueryExecution>(
            "SELECT * FROM query_executions WHERE workspace_id = $1 AND purpose = 'EDITOR' ORDER BY executed_at DESC LIMIT 50",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String> {
        sqlx::query_as::<_, QueryExecution>(
            "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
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
        let current = sqlx::query_as::<_, QueryExecution>(
            "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;

        let Some(mut execution) = current else {
            return Ok(None);
        };

        let outcome = execution.request_cancellation(Utc::now());

        let updated = match outcome {
            CancellationOutcome::CancelledImmediate => {
                sqlx::query_as::<_, QueryExecution>(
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
                sqlx::query_as::<_, QueryExecution>(
                    "UPDATE query_executions SET cancel_requested = true WHERE id = $1 RETURNING *",
                )
                .bind(job_id)
                .fetch_one(&mut *transaction)
                .await
                .map_err(|e| e.to_string())?
            }
            CancellationOutcome::AlreadyTerminal => execution,
        };

        transaction.commit().await.map_err(|e| e.to_string())?;
        notify_query(&self.pool, job_id).await;
        Ok(Some(updated))
    }

    async fn submit(
        &self,
        execution_id: Uuid,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecution, String> {
        let command = QueryExecutionCommand::new(
            execution_id,
            workspace_id,
            provider,
            db_path,
            sql,
            purpose,
        )?;
        let kind = DurableTaskKind::QueryExecution;
        let route = self.router.route(kind, workspace_id);
        let envelope = WorkflowDispatchEnvelope::from_command_for_route(
            kind,
            execution_id,
            workspace_id,
            kind.format_workflow_id(execution_id),
            route,
            &command,
        )?;

        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let engine = sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM query_engines WHERE workspace_id = $1 LIMIT 1",
        )
        .bind(workspace_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let inserted = sqlx::query_as::<_, QueryExecution>(
            "INSERT INTO query_executions (id, workspace_id, environment_id, query_engine_id, sql_text, purpose, status, cancel_requested, environment_provider, environment_db_path) VALUES ($1, $2, $3, $4, $5, $6, 'QUEUED', false, $7, $8) ON CONFLICT (id) DO NOTHING RETURNING *",
        )
        .bind(execution_id)
        .bind(workspace_id)
        .bind(environment_id)
        .bind(engine)
        .bind(sql)
        .bind(purpose)
        .bind(provider)
        .bind(db_path)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let (row, inserted_new) = match inserted {
            Some(row) => {
                PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope).await?;
                (row, true)
            }
            None => {
                let existing = sqlx::query_as::<_, QueryExecution>(
                    "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2",
                )
                .bind(execution_id)
                .bind(workspace_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Query execution ID conflicts with another workspace".to_string())?;
                if !PostgresWorkflowDispatchOutboxRepository::exists_for_task_conn(
                    &mut tx,
                    kind,
                    execution_id,
                )
                .await?
                {
                    PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope)
                        .await?;
                }
                (existing, false)
            }
        };

        tx.commit().await.map_err(|e| e.to_string())?;
        if inserted_new {
            notify_query(&self.pool, row.id).await;
        }
        Ok(row)
    }

    async fn find_task(&self, execution_id: Uuid) -> Result<Option<QueryExecutionTask>, String> {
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
        sqlx::query_scalar("SELECT result FROM query_executions WHERE id = $1")
            .bind(execution_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    async fn start_execution(&self, execution_id: Uuid) -> Result<(), String> {
        sqlx::query(
            "UPDATE query_executions SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), error_message = NULL
             WHERE id = $1 AND status IN ('QUEUED', 'RUNNING', 'FAILED') AND NOT cancel_requested",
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
            "UPDATE query_executions
             SET status = CASE WHEN cancel_requested THEN 'CANCELLED' ELSE $2 END,
                 result = CASE WHEN cancel_requested THEN NULL ELSE $3::jsonb END,
                 error_message = CASE WHEN cancel_requested THEN 'Query cancelled' ELSE $4 END,
                 completed_at = NOW()
             WHERE id = $1 AND status = 'RUNNING'",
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
            "UPDATE query_executions SET status = 'CANCELLED', error_message = 'Query cancelled', completed_at = NOW()
             WHERE id = $1 AND status IN ('QUEUED', 'RUNNING')",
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
            "UPDATE query_executions
             SET status = CASE WHEN cancel_requested THEN 'CANCELLED' ELSE 'FAILED' END,
                 error_message = CASE WHEN cancel_requested THEN 'Query cancelled' ELSE $2 END,
                 completed_at = NOW()
             WHERE id = $1 AND status NOT IN ('COMPLETED', 'CANCELLED')",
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
            "DELETE FROM query_executions q
             WHERE id IN (
                 SELECT id FROM query_executions
                 WHERE workspace_id = $1 AND status IN ('COMPLETED', 'FAILED', 'CANCELLED')
                 ORDER BY executed_at DESC OFFSET 100
             )
             AND NOT (
                 COALESCE(q.completed_at > NOW() - INTERVAL '1 day', false)
                 AND EXISTS (
                     SELECT 1 FROM workflow_dispatch_outbox d
                     WHERE d.task_kind = 'query_execution' AND d.task_id = q.id
                       AND d.workspace_id = q.workspace_id AND d.orchestrator = 'python'
                 )
             )",
        )
        .bind(workspace_id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(())
    }
}

pub(super) async fn notify_query(pool: &PgPool, execution_id: Uuid) {
    let _ = sqlx::query("SELECT pg_notify('query_execution_events', $1)")
        .bind(execution_id.to_string())
        .execute(pool)
        .await;
}
