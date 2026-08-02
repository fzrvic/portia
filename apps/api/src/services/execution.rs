use sqlx::PgPool;
use uuid::Uuid;

use crate::models::{QueryExecution, QueryExecutionEvent};

pub async fn list(pool: &PgPool, workspace_id: Uuid) -> Result<Vec<QueryExecution>, sqlx::Error> {
    sqlx::query_as::<_, QueryExecution>(
        "SELECT * FROM query_executions WHERE workspace_id = $1 ORDER BY executed_at DESC LIMIT 50",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

pub async fn create(
    pool: &PgPool,
    workspace_id: Uuid,
    event: &QueryExecutionEvent,
) -> Result<QueryExecution, sqlx::Error> {
    let execution_id = if event.id.is_nil() {
        Uuid::new_v4()
    } else {
        event.id
    };
    sqlx::query_as::<_, QueryExecution>(
        "INSERT INTO query_executions (id, workspace_id, query_engine_id, dataset_id, sql_text, status, execution_time_ms, row_count, error_message) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING *",
    )
    .bind(execution_id)
    .bind(workspace_id)
    .bind(event.query_engine_id)
    .bind(event.dataset_id)
    .bind(&event.sql_text)
    .bind(&event.status)
    .bind(event.execution_time_ms)
    .bind(event.row_count)
    .bind(&event.error_message)
    .fetch_one(pool)
    .await
}

pub async fn upsert(
    pool: &PgPool,
    workspace_id: Uuid,
    event: &QueryExecutionEvent,
) -> Result<QueryExecution, sqlx::Error> {
    let execution_id = if event.id.is_nil() {
        Uuid::new_v4()
    } else {
        event.id
    };
    sqlx::query_as::<_, QueryExecution>(
        "INSERT INTO query_executions (id, workspace_id, query_engine_id, dataset_id, sql_text, status, execution_time_ms, row_count, error_message)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (id) DO UPDATE SET status = EXCLUDED.status, execution_time_ms = EXCLUDED.execution_time_ms, row_count = EXCLUDED.row_count, error_message = EXCLUDED.error_message
         RETURNING *",
    )
    .bind(execution_id)
    .bind(workspace_id)
    .bind(event.query_engine_id)
    .bind(event.dataset_id)
    .bind(&event.sql_text)
    .bind(&event.status)
    .bind(event.execution_time_ms)
    .bind(event.row_count)
    .bind(&event.error_message)
    .fetch_one(pool)
    .await
}

pub fn event(execution: QueryExecution) -> QueryExecutionEvent {
    QueryExecutionEvent {
        id: execution.id,
        workspace_id: execution.workspace_id,
        query_engine_id: execution.query_engine_id,
        dataset_id: execution.dataset_id,
        sql_text: execution.sql_text,
        status: execution.status,
        execution_time_ms: execution.execution_time_ms,
        row_count: execution.row_count,
        error_message: execution.error_message,
    }
}
