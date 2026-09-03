use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::{
    application::{
        ports::dataset::DatasetReconciliationJobRecord as DatasetReconciliationJob,
        DatasetApplicationService,
    },
    domain::datasets::Dataset,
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

fn service(state: &AppState) -> DatasetApplicationService {
    DatasetApplicationService::with_launcher(
        state.dataset_repo.clone(),
        state.lake_repo.clone(),
        state.dataset_job_repo.clone(),
        Arc::new(state.temporal.clone()),
    )
    .with_outbox(state.workflow_dispatch_outbox_repo.clone())
}

fn map_dataset_error(err: String) -> (StatusCode, String) {
    if err.contains("already exists") {
        (StatusCode::CONFLICT, err)
    } else if err.contains("not found") {
        (StatusCode::NOT_FOUND, err)
    } else if err.contains("valid") || err.contains("invalid") || err.contains("name is required") {
        (StatusCode::BAD_REQUEST, err)
    } else if err.contains("Unable to start dataset reconciliation") {
        (StatusCode::SERVICE_UNAVAILABLE, err)
    } else {
        internal_error_string(err)
    }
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
    service(&state)
        .list_datasets(workspace_id)
        .await
        .map(Json)
        .map_err(internal_error_string)
}

pub async fn create_dataset(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateDatasetReq>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    service(&state)
        .create_dataset(
            workspace_id,
            payload.name,
            payload.description,
            payload.lake_table_ids,
        )
        .await
        .map(|job| (StatusCode::ACCEPTED, Json(job)))
        .map_err(map_dataset_error)
}

pub async fn update_dataset(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, dataset_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpdateDatasetReq>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    service(&state)
        .update_dataset(
            workspace_id,
            dataset_id,
            payload.description,
            payload.lake_table_ids,
        )
        .await
        .map(|job| (StatusCode::ACCEPTED, Json(job)))
        .map_err(map_dataset_error)
}

pub async fn delete_dataset(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, dataset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    service(&state)
        .delete_dataset(workspace_id, dataset_id)
        .await
        .map(|job| (StatusCode::ACCEPTED, Json(job)))
        .map_err(map_dataset_error)
}

pub async fn get_dataset_reconciliation_job(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DatasetReconciliationJob>> {
    service(&state)
        .get_reconciliation_job(workspace_id, job_id)
        .await
        .map_err(internal_error_string)?
        .map(Json)
        .ok_or((
            StatusCode::NOT_FOUND,
            "Dataset reconciliation job not found".to_string(),
        ))
}
