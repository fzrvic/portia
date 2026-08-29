use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    Json, Router,
};
use futures_util::stream;
use uuid::Uuid;

use crate::{
    application::{
        ports::query_execution::{
            QueryExecutionRecord as QueryExecution, QueryResultRecord as QueryResult,
        },
        QueryExecutionApplicationService,
    },
    AppState,
};

use super::{internal_error, internal_error_string, ApiResult};

fn service(state: &AppState) -> QueryExecutionApplicationService {
    QueryExecutionApplicationService::new(state.query_execution_repo.clone())
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/workspaces/:id/executions", axum::routing::get(list))
        .route(
            "/api/workspaces/:id/executions/events",
            axum::routing::get(events),
        )
        .route(
            "/api/workspaces/:id/executions/:job_id",
            axum::routing::get(get),
        )
        .route(
            "/api/workspaces/:id/executions/:job_id/result",
            axum::routing::get(result),
        )
        .route(
            "/api/workspaces/:id/executions/:job_id/cancel",
            axum::routing::post(cancel),
        )
}

pub async fn list(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<QueryExecution>>> {
    service(&state)
        .list_executions(workspace_id)
        .await
        .map(Json)
        .map_err(internal_error_string)
}

pub async fn get(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<QueryExecution>> {
    let job = service(&state)
        .get_execution(workspace_id, job_id)
        .await
        .map_err(internal_error_string)?
        .ok_or((StatusCode::NOT_FOUND, "Query job not found".to_string()))?;

    Ok(Json(job))
}

pub async fn result(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, job_id)): Path<(Uuid, Uuid)>,
) -> Response {
    let record = match service(&state).get_result(workspace_id, job_id).await {
        Ok(Some(record)) => record,
        Ok(None) => {
            return (StatusCode::NOT_FOUND, "Query job not found").into_response();
        }
        Err(error) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, error).into_response();
        }
    };
    match record {
        (status, Some(value), _) if status == "COMPLETED" => {
            match serde_json::from_value::<QueryResult>(value) {
                Ok(result) => Json(result).into_response(),
                Err(error) => {
                    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response()
                }
            }
        }
        (status, None, _) if status == "COMPLETED" => (
            StatusCode::GONE,
            Json(serde_json::json!({
                "status": status,
                "error": "Stored result is unavailable for this historical execution",
            })),
        )
            .into_response(),
        (status, _, error) if matches!(status.as_str(), "FAILED" | "CANCELLED") => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"status": status, "error": error})),
        )
            .into_response(),
        (status, _, _) => (
            StatusCode::ACCEPTED,
            Json(serde_json::json!({"status": status})),
        )
            .into_response(),
    }
}

pub async fn cancel(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<QueryExecution>> {
    let workflow_id = format!("query-execution-{job_id}");
    let _ = state.temporal.cancel_workflow(&workflow_id).await;

    state
        .jobs
        .cancel(workspace_id, job_id)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "Query job not found".to_string()))
}

pub async fn events(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let receiver = state.jobs.subscribe();
    let events = stream::unfold(receiver, move |mut receiver| async move {
        loop {
            match receiver.recv().await {
                Ok(job) if job.workspace_id == workspace_id => {
                    let event = Event::default()
                        .id(job.id.to_string())
                        .event(job.status.to_ascii_lowercase())
                        .json_data(job)
                        .expect("query job serialization cannot fail");
                    return Some((Ok(event), receiver));
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    Sse::new(events).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}
