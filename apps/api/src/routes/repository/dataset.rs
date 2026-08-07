use std::sync::Arc;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json, Router,
};
use uuid::Uuid;

use crate::{
    models::{CreateRepositoryDatasetReq, DatasetReconciliationJob, RepositoryDataset, UpdateRepositoryDatasetReq},
    routes::{internal, ApiResult},
    services::repository,
    AppState,
};
use super::{valid_name, start_reconciliation};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/workspaces/:id/repository/datasets",
            axum::routing::get(list_repository_datasets).post(create_repository_dataset),
        )
        .route(
            "/api/workspaces/:id/repository/datasets/:dataset_id",
            axum::routing::patch(update_repository_dataset)
                .delete(delete_repository_dataset),
        )
        .route(
            "/api/workspaces/:id/repository/dataset-jobs/:job_id",
            axum::routing::get(get_dataset_reconciliation_job),
        )
}

pub async fn list_repository_datasets(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<RepositoryDataset>>> {
    state.repository_dataset_repo.list_repository_datasets(workspace_id)
        .await
        .map(Json)
        .map_err(internal)
}

pub async fn create_repository_dataset(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateRepositoryDatasetReq>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    let name = valid_name(payload.name)?;
    let exists_in_repo = state.repository_dataset_repo.repository_dataset_name_exists(workspace_id, &name)
        .await
        .map_err(internal)?;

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

pub async fn update_repository_dataset(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, dataset_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpdateRepositoryDatasetReq>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    let dataset = state.repository_dataset_repo.find_repository_dataset_with_tables(workspace_id, dataset_id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "Repository dataset not found".to_string()))?;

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

pub async fn delete_repository_dataset(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, dataset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    let dataset = state.repository_dataset_repo.find_repository_dataset_with_tables(workspace_id, dataset_id)
        .await
        .map_err(internal)?;

    if dataset.is_none() {
        return Err((
            StatusCode::NOT_FOUND,
            "Repository dataset not found".to_string(),
        ));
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
    state.dataset_job_repo.get_dataset_reconciliation_job(workspace_id, job_id)
        .await
        .map_err(internal)?
        .map(Json)
        .ok_or((
            StatusCode::NOT_FOUND,
            "Dataset reconciliation job not found".to_string(),
        ))
}
