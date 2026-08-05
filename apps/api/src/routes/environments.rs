use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use uuid::Uuid;

use crate::{
    models::{CreateEnvironmentReq, DataEnvironment, ExecuteQueryReq, LoadDatasetReq, TableSchema},
    services::{environment, execution::SubmitError, sql_engine},
    AppState,
};

use super::ApiResult;

pub async fn list(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<DataEnvironment>>> {
    environment::list(&state.pool, workspace_id)
        .await
        .map(Json)
        .map_err(internal_error)
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateEnvironmentReq>,
) -> ApiResult<Json<DataEnvironment>> {
    environment::create(&state.pool, workspace_id, payload)
        .await
        .map(Json)
        .map_err(service_error)
}

pub async fn load_dataset(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, environment_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<LoadDatasetReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let environment = find(&state, workspace_id, environment_id).await?;
    let loaded = environment::load_dataset(&state.pool, environment, payload.dataset_id)
        .await
        .map_err(service_error)?;
    Ok(Json(serde_json::json!({
        "success": true,
        "dataset_id": loaded.dataset_id,
        "db_path": loaded.db_path,
    })))
}

pub async fn schema(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, environment_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<TableSchema>>> {
    let environment = find(&state, workspace_id, environment_id).await?;
    let db_path = environment
        .config
        .get("db_path")
        .and_then(|value| value.as_str())
        .ok_or((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Environment database path is not configured".to_string(),
        ))?;
    sql_engine::schema(environment.provider_type, db_path.to_string())
        .await
        .map(Json)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))
}

pub async fn query(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, environment_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<ExecuteQueryReq>,
) -> Response {
    let environment = match find(&state, workspace_id, environment_id).await {
        Ok(environment) => environment,
        Err(error) => return error.into_response(),
    };
    if payload.sql_text.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, "SQL text cannot be empty").into_response();
    }
    let purpose = payload
        .purpose
        .unwrap_or_else(|| "EDITOR".to_string())
        .to_uppercase();
    if !matches!(purpose.as_str(), "EDITOR" | "PREVIEW") {
        return (
            StatusCode::BAD_REQUEST,
            "Query purpose must be EDITOR or PREVIEW",
        )
            .into_response();
    }
    let job = state
        .jobs
        .submit(workspace_id, &environment, payload.sql_text, purpose)
        .await;
    match job {
        Ok(job) => {
            let wf_input = crate::workflows::query_execution::QueryExecutionInput {
                execution_id: job.id,
                workspace_id,
                environment_provider: environment.provider_type.clone(),
                environment_db_path: environment
                    .config
                    .get("db_path")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                sql_text: job.sql_text.clone(),
                purpose: job.purpose.clone(),
            };
            if let Err(error) = state.temporal.start_query_execution(wf_input).await {
                let _ = sqlx::query("UPDATE query_executions SET status='FAILED', error_message=$2, completed_at=NOW() WHERE id=$1")
                    .bind(job.id).bind(&error).execute(&state.pool).await;
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    format!("Unable to start query workflow: {error}"),
                )
                    .into_response();
            }
            (StatusCode::ACCEPTED, Json(job)).into_response()
        }
        Err(SubmitError::Database(error)) => internal_error(error).into_response(),
    }
}

async fn find(
    state: &AppState,
    workspace_id: Uuid,
    environment_id: Uuid,
) -> ApiResult<DataEnvironment> {
    environment::find(&state.pool, workspace_id, environment_id)
        .await
        .map_err(internal_error)?
        .ok_or((
            StatusCode::NOT_FOUND,
            "Data Environment not found".to_string(),
        ))
}

fn internal_error(error: sqlx::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

fn service_error(error: String) -> (StatusCode, String) {
    let status = if error.starts_with("Unsupported")
        || error.starts_with("Invalid")
        || error.contains("must be a JSON object")
    {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    (status, error)
}
