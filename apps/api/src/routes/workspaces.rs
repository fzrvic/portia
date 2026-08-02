use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use uuid::Uuid;

use crate::{
    models::{CreateWorkspaceReq, Workspace},
    services::workspace,
    AppState,
};

use super::ApiResult;

pub async fn get_me(State(state): State<Arc<AppState>>) -> ApiResult<Json<serde_json::Value>> {
    let user = workspace::default_user(&state.pool)
        .await
        .map_err(internal_error)?
        .ok_or((StatusCode::NOT_FOUND, "No default user found".to_string()))?;
    let workspaces = workspace::list_for_user(&state.pool, user.id)
        .await
        .map_err(internal_error)?;
    Ok(Json(serde_json::json!({
        "user": user,
        "workspaces": workspaces,
    })))
}

pub async fn list(State(state): State<Arc<AppState>>) -> ApiResult<Json<Vec<Workspace>>> {
    workspace::list(&state.pool)
        .await
        .map(Json)
        .map_err(internal_error)
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateWorkspaceReq>,
) -> ApiResult<Json<Workspace>> {
    workspace::create_for_default_user(&state.pool, &payload.name, payload.description.as_deref())
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "No default user found".to_string()))
}

pub async fn details(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<workspace::WorkspaceDetails>> {
    workspace::details(&state.pool, id)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "Workspace not found".to_string()))
}

fn internal_error(error: sqlx::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}
