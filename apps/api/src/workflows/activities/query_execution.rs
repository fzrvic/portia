use std::sync::{Arc, Mutex};

use sqlx::{FromRow, PgPool};
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{activity_error, JobActivities};
use crate::{
    infrastructure::duckdb::sql_engine, models::QueryResult,
    workflows::query_execution::QueryExecutionOutput,
};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    execution_id: Uuid,
) -> Result<QueryExecutionOutput, ActivityError> {
    let _permit = activities
        .query_slots
        .acquire()
        .await
        .map_err(activity_error)?;
    match run_inner(&activities, ctx, execution_id).await {
        Ok(output) => Ok(output),
        Err(error) => {
            let _ = sqlx::query("UPDATE query_executions SET status='FAILED', error_message=$2, completed_at=NOW() WHERE id=$1 AND status NOT IN ('COMPLETED','CANCELLED')")
                .bind(execution_id).bind(&error).execute(&activities.pool).await;
            notify_query(&activities.pool, execution_id).await;
            Err(activity_error(error))
        }
    }
}

async fn run_inner(
    activities: &JobActivities,
    ctx: ActivityContext,
    execution_id: Uuid,
) -> Result<QueryExecutionOutput, String> {
    #[derive(FromRow)]
    struct Input {
        workspace_id: Uuid,
        environment_provider: Option<String>,
        environment_db_path: Option<String>,
        sql_text: String,
        status: String,
        cancel_requested: bool,
    }
    let input = sqlx::query_as::<_, Input>("SELECT workspace_id,environment_provider,environment_db_path,sql_text,status,cancel_requested FROM query_executions WHERE id=$1")
        .bind(execution_id).fetch_one(&activities.pool).await.map_err(|e| e.to_string())?;
    if input.status == "COMPLETED" {
        let value: serde_json::Value =
            sqlx::query_scalar("SELECT result FROM query_executions WHERE id=$1")
                .bind(execution_id)
                .fetch_one(&activities.pool)
                .await
                .map_err(|e| e.to_string())?;
        let result: QueryResult = serde_json::from_value(value).map_err(|e| e.to_string())?;
        return Ok(query_output(execution_id, result));
    }
    if input.cancel_requested || ctx.is_cancelled() {
        return Err("Query cancelled".to_string());
    }
    sqlx::query("UPDATE query_executions SET status='RUNNING', started_at=COALESCE(started_at,NOW()), error_message=NULL WHERE id=$1")
        .bind(execution_id).execute(&activities.pool).await.map_err(|e| e.to_string())?;
    notify_query(&activities.pool, execution_id).await;
    let interrupt = Arc::new(Mutex::new(None::<sql_engine::EngineInterrupt>));
    let cancel_interrupt = interrupt.clone();
    let cancel_ctx = ctx.clone();
    let cancel_watch = tokio::spawn(async move {
        cancel_ctx.cancelled().await;
        if let Ok(guard) = cancel_interrupt.lock() {
            if let Some(handle) = guard.as_ref() {
                handle.interrupt();
            }
        }
    });
    let register_interrupt = move |handle| {
        if let Ok(mut slot) = interrupt.lock() {
            *slot = Some(handle);
        }
    };
    let result = sql_engine::query(
        input
            .environment_provider
            .ok_or_else(|| "Query provider is not configured".to_string())?,
        input
            .environment_db_path
            .ok_or_else(|| "Query database path is not configured".to_string())?,
        input.sql_text,
        register_interrupt,
    )
    .await;
    cancel_watch.abort();
    if ctx.is_cancelled() {
        sqlx::query("UPDATE query_executions SET status='CANCELLED', error_message='Query cancelled', completed_at=NOW() WHERE id=$1")
            .bind(execution_id).execute(&activities.pool).await.map_err(|e| e.to_string())?;
        notify_query(&activities.pool, execution_id).await;
        return Err("Query cancelled".to_string());
    }
    let status = if result.error.is_some() {
        "FAILED"
    } else {
        "COMPLETED"
    };
    let result_json = result
        .error
        .is_none()
        .then(|| serde_json::to_value(&result).map_err(|e| e.to_string()))
        .transpose()?;
    sqlx::query("UPDATE query_executions SET status=$2,result=$3,execution_time_ms=$4,row_count=$5,error_message=$6,completed_at=NOW() WHERE id=$1")
        .bind(execution_id).bind(status).bind(result_json).bind(result.execution_time_ms).bind(result.row_count as i32).bind(result.error.clone())
        .execute(&activities.pool).await.map_err(|e| e.to_string())?;
    notify_query(&activities.pool, execution_id).await;
    sqlx::query("DELETE FROM query_executions WHERE id IN (SELECT id FROM query_executions WHERE workspace_id=$1 AND status IN ('COMPLETED','FAILED','CANCELLED') ORDER BY executed_at DESC OFFSET 100)")
        .bind(input.workspace_id).execute(&activities.pool).await.map_err(|e| e.to_string())?;
    Ok(query_output(execution_id, result))
}

fn query_output(execution_id: Uuid, result: QueryResult) -> QueryExecutionOutput {
    QueryExecutionOutput {
        execution_id,
        columns: result.columns,
        rows: result.rows,
        row_count: result.row_count,
        execution_time_ms: result.execution_time_ms,
        truncated: result.truncated,
        error: result.error,
    }
}

async fn notify_query(pool: &PgPool, id: Uuid) {
    let _ = sqlx::query("SELECT pg_notify('query_execution_events', $1)")
        .bind(id.to_string())
        .execute(pool)
        .await;
}
