use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use uuid::Uuid;

use crate::{
    models::{CreateWorkspaceReq, Workspace},
    services::{repository, workspace},
    AppState,
};

use super::{internal_error, ApiResult};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/auth/me", get(get_me))
        .route(
            "/api/workspaces",
            get(list).post(create),
        )
        .route(
            "/api/workspaces/:id",
            get(details).delete(delete),
        )
}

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

pub async fn delete(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let files = workspace::delete(&state.pool, id)
        .await
        .map_err(internal_error)?
        .ok_or((StatusCode::NOT_FOUND, "Workspace not found".to_string()))?;
    for asset_id in files.raw_asset_ids {
        let _ = tokio::fs::remove_dir_all(repository::raw_dir(asset_id)).await;
    }
    let lake_dir = repository::lake_catalog(id)
        .parent()
        .expect("lake catalog has a workspace directory")
        .to_owned();
    let _ = tokio::fs::remove_dir_all(lake_dir).await;
    for environment_id in files.environment_ids {
        let _ = tokio::fs::remove_dir_all(format!("./data/env_storage/{environment_id}")).await;
        let _ = tokio::fs::remove_dir_all(format!(
            "./data/env_storage/repository/environments/{environment_id}"
        ))
        .await;
    }
    Ok(StatusCode::NO_CONTENT)
}
