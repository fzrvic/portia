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
        ports::environment::{
            CreateEnvironmentInput, DataEnvironmentRecord as DataEnvironment,
            TableSchemaRecord as TableSchema,
        },
        EnvironmentApplicationService,
    },
    AppState,
};

use super::{internal_error_string, service_error, ApiResult};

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
    EnvironmentApplicationService::with_dependencies(
        state.environment_repo.clone(),
        state.environment_schema_inspector.clone(),
        state.environment_database_provisioner.clone(),
    )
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
    let valid_name = crate::domain::environments::validate_environment_name(&payload.name)
        .map_err(super::bad)?;
    let valid_provider = payload
        .provider_type
        .parse::<crate::domain::environments::ProviderType>()
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    service(&state)
        .create_environment(
            workspace_id,
            CreateEnvironmentInput {
                name: valid_name,
                provider_type: valid_provider.as_str().to_string(),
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
    service(&state)
        .get_schema(workspace_id, environment_id)
        .await
        .map(Json)
        .map_err(|error| {
            if error.contains("not found") {
                (StatusCode::NOT_FOUND, error)
            } else {
                (StatusCode::INTERNAL_SERVER_ERROR, error)
            }
        })
}

fn query_service(state: &AppState) -> crate::application::QueryExecutionApplicationService {
    crate::application::QueryExecutionApplicationService::with_launcher(
        state.query_execution_repo.clone(),
        Arc::new(state.temporal.clone()),
    )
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
    let valid_sql = match crate::domain::query_execution::validate_sql(&payload.sql_text) {
        Ok(sql) => sql,
        Err(_) => return (StatusCode::BAD_REQUEST, "SQL text cannot be empty").into_response(),
    };
    let purpose = match payload
        .purpose
        .as_deref()
        .unwrap_or("EDITOR")
        .parse::<crate::domain::query_execution::QueryPurpose>()
    {
        Ok(purpose) => purpose,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                "Query purpose must be EDITOR or PREVIEW",
            )
                .into_response();
        }
    };
    let db_path = environment
        .config
        .get("db_path")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    match query_service(&state)
        .submit_query(
            workspace_id,
            environment.id,
            &environment.provider_type,
            db_path,
            &valid_sql,
            purpose.as_str(),
        )
        .await
    {
        Ok(job) => (StatusCode::ACCEPTED, Json(job)).into_response(),
        Err(error) => {
            if error.contains("workflow") || error.contains("temporal") {
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    format!("Unable to start query workflow: {error}"),
                )
                    .into_response()
            } else {
                internal_error_string(error).into_response()
            }
        }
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
