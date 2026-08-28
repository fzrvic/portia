use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::{
    application::{
        ports::environment::{CreateEnvironmentInput, DataEnvironmentRecord as DataEnvironment},
        EnvironmentApplicationService,
    },
    infrastructure::duckdb::sql_engine::{self, TableSchema},
    infrastructure::postgres::execution::SubmitError,
    AppState,
};

use super::{internal_error, internal_error_string, service_error, ApiResult};

#[derive(Debug, Deserialize)]
pub struct CreateEnvironmentReq {
    pub name: String,
    pub provider_type: String, // 'DUCKDB', 'SQLITE'
    pub config: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct ExecuteQueryReq {
    pub sql_text: String,
    pub purpose: Option<String>,
}

fn service(state: &AppState) -> EnvironmentApplicationService {
    EnvironmentApplicationService::new(state.environment_repo.clone())
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/workspaces/:id/environments", get(list).post(create))
        .route(
            "/api/workspaces/:id/environments/:env_id/schema",
            get(schema),
        )
        .route(
            "/api/workspaces/:id/environments/:env_id/query",
            post(query),
        )
}

pub async fn list(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<DataEnvironment>>> {
    service(&state)
        .list_environments(workspace_id)
        .await
        .map(Json)
        .map_err(internal_error_string)
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateEnvironmentReq>,
) -> ApiResult<Json<DataEnvironment>> {
    service(&state)
        .create_environment(
            workspace_id,
            CreateEnvironmentInput {
                name: payload.name,
                provider_type: payload.provider_type,
                config: payload.config,
            },
        )
        .await
        .map(Json)
        .map_err(service_error)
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
    service(state)
        .ensure_environment(workspace_id, environment_id)
        .await
        .map_err(|e| {
            if e.contains("not found") {
                (StatusCode::NOT_FOUND, e)
            } else {
                internal_error_string(e)
            }
        })
}
