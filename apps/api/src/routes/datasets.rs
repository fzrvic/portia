use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use super::{start_reconciliation, valid_name};
use crate::{
    application::ports::dataset::{
        DatasetReconciliationJobRecord as DatasetReconciliationJob, DatasetRecord as Dataset,
    },
    routes::{internal_error_string, ApiResult},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct CreateDatasetReq {
    pub name: String,
    pub description: Option<String>,
    pub lake_table_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UpdateDatasetReq {
    pub description: Option<String>,
    pub lake_table_ids: Vec<Uuid>,
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/workspaces/:id/datasets",
            axum::routing::get(list_datasets).post(create_dataset),
        )
        .route(
            "/api/workspaces/:id/datasets/:dataset_id",
            axum::routing::patch(update_dataset).delete(delete_dataset),
        )
        .route(
            "/api/workspaces/:id/dataset-jobs/:job_id",
            axum::routing::get(get_dataset_reconciliation_job),
        )
}

pub async fn list_datasets(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Dataset>>> {
    state
        .dataset_repo
        .list(workspace_id)
        .await
        .map(Json)
        .map_err(internal_error_string)
}

pub async fn create_dataset(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateDatasetReq>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    let name = valid_name(payload.name)?;
    let exists_in_repo = state
        .dataset_repo
        .exists(workspace_id, &name)
        .await
        .map_err(internal_error_string)?;

    if exists_in_repo {
        return Err((
            StatusCode::CONFLICT,
            "Dataset name already exists".to_string(),
        ));
    }
    start_reconciliation(
        &state,
        workspace_id,
        Uuid::new_v4(),
        "CREATE",
        Some(name),
        payload.description.filter(|v| !v.trim().is_empty()),
        payload.lake_table_ids,
    )
    .await
}

pub async fn update_dataset(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, dataset_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpdateDatasetReq>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    let dataset = state
        .dataset_repo
        .find(workspace_id, dataset_id)
        .await
        .map_err(internal_error_string)?
        .ok_or((StatusCode::NOT_FOUND, "Dataset not found".to_string()))?;

    start_reconciliation(
        &state,
        workspace_id,
        dataset_id,
        "UPDATE",
        Some(dataset.name),
        payload.description.filter(|v| !v.trim().is_empty()),
        payload.lake_table_ids,
    )
    .await
}

pub async fn delete_dataset(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, dataset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    let dataset = state
        .dataset_repo
        .find(workspace_id, dataset_id)
        .await
        .map_err(internal_error_string)?;

    if dataset.is_none() {
        return Err((StatusCode::NOT_FOUND, "Dataset not found".to_string()));
    }
    start_reconciliation(
        &state,
        workspace_id,
        dataset_id,
        "DELETE",
        None,
        None,
        vec![],
    )
    .await
}

pub async fn get_dataset_reconciliation_job(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DatasetReconciliationJob>> {
    state
        .dataset_job_repo
        .get_dataset_reconciliation_job(workspace_id, job_id)
        .await
        .map_err(internal_error_string)?
        .map(Json)
        .ok_or((
            StatusCode::NOT_FOUND,
            "Dataset reconciliation job not found".to_string(),
        ))
}
