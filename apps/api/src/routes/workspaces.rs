use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::{
    application::{
        ports::workspace::{
            WorkspaceDetailsRecord as WorkspaceDetails, WorkspaceRecord as Workspace,
        },
        WorkspaceApplicationService,
    },
    infrastructure::{duckdb::lake, storage::raw},
    AppState,
};

use super::{internal_error_string, ApiResult};

#[derive(Debug, Deserialize)]
pub struct CreateWorkspaceReq {
    pub name: String,
    pub description: Option<String>,
}

fn service(state: &AppState) -> WorkspaceApplicationService {
    WorkspaceApplicationService::new(state.workspace_repo.clone())
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/auth/me", get(get_me))
        .route("/api/workspaces", get(list).post(create))
        .route("/api/workspaces/:id", get(details).delete(delete))
}

pub async fn get_me(State(state): State<Arc<AppState>>) -> ApiResult<Json<serde_json::Value>> {
    let service = service(&state);
    let user = service
        .get_default_user()
        .await
        .map_err(internal_error_string)?
        .ok_or((StatusCode::NOT_FOUND, "No default user found".to_string()))?;
    let workspaces = state
        .workspace_repo
        .list_for_user(user.id)
        .await
        .map_err(internal_error_string)?;
    Ok(Json(serde_json::json!({
        "user": user,
        "workspaces": workspaces,
    })))
}

pub async fn list(State(state): State<Arc<AppState>>) -> ApiResult<Json<Vec<Workspace>>> {
    service(&state)
        .list_workspaces()
        .await
        .map(Json)
        .map_err(internal_error_string)
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateWorkspaceReq>,
) -> ApiResult<Json<Workspace>> {
    service(&state)
        .create_workspace(&payload.name, payload.description.as_deref())
        .await
        .map(Json)
        .map_err(internal_error_string)
}

pub async fn details(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<WorkspaceDetails>> {
    service(&state)
        .get_details(id)
        .await
        .map_err(internal_error_string)?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "Workspace not found".to_string()))
}

pub async fn delete(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let files = state
        .workspace_repo
        .delete(id)
        .await
        .map_err(internal_error_string)?
        .ok_or((StatusCode::NOT_FOUND, "Workspace not found".to_string()))?;
    for asset_id in files.raw_asset_ids {
        raw::delete_asset(asset_id)
            .await
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
        let _ = tokio::fs::remove_dir_all(raw::raw_dir(asset_id)).await;
    }
    let lake_dir = lake::lake_catalog(id)
        .parent()
        .expect("lake catalog has a workspace directory")
        .to_owned();
    let _ = tokio::fs::remove_dir_all(lake_dir).await;
    crate::infrastructure::storage::object_storage::delete_prefix(&format!("lake/{id}"))
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    for environment_id in files.environment_ids {
        let _ = tokio::fs::remove_dir_all(format!("./data/env_storage/{environment_id}")).await;
        let _ = tokio::fs::remove_dir_all(format!(
            "./data/env_storage/repository/environments/{environment_id}"
        ))
        .await;
    }
    Ok(StatusCode::NO_CONTENT)
}
