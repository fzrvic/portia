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
    AppState,
};

use super::{internal_error_string, ApiResult};

#[derive(Debug, Deserialize)]
pub struct CreateWorkspaceReq {
    pub name: String,
    pub description: Option<String>,
}

fn service(state: &AppState) -> WorkspaceApplicationService {
    WorkspaceApplicationService::with_dependencies(
        state.workspace_repo.clone(),
        state.workspace_cleaner.clone(),
        state.environment_repo.clone(),
        state.environment_database_provisioner.clone(),
    )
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
    let workspaces = service
        .list_workspaces_for_user(user.id)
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
    let files = service(&state)
        .delete_workspace(id)
        .await
        .map_err(internal_error_string)?;
    if files.is_some() {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "Workspace not found".to_string()))
    }
}
