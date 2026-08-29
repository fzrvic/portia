use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::{
    application::{
        ports::{
            dataset::DatasetReconciliationJobRecord as DatasetReconciliationJob,
            lake::{
                LakeImportJobRecord as LakeImportJob, LakeTableOriginRecord as LakeTableOrigin,
                LakeTableRecord as LakeTable,
            },
            workspace_lake_refresh::EnvironmentLakeRefreshState,
        },
        LakeApplicationService,
    },
    routes::{internal_error_string, ApiResult},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct CreateLakeTableFromQueryReq {
    pub name: String,
    pub execution_id: Uuid,
    pub dataset_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct CreateLakeTableFromQueryRes {
    pub lake_table: LakeTable,
    pub reconciliation_job: Option<DatasetReconciliationJob>,
}

#[derive(Debug, Deserialize)]
pub struct CreateLakeImportReq {
    pub raw_file_ids: Vec<Uuid>,
    pub table_names: std::collections::HashMap<Uuid, String>,
}

fn lake_service(state: &AppState) -> LakeApplicationService {
    LakeApplicationService::with_dependencies(
        state.lake_repo.clone(),
        state.lake_job_repo.clone(),
        state.lake_catalog_manager.clone(),
        Arc::new(state.temporal.clone()),
        state.raw_repo.clone(),
        state.raw_storage.clone(),
    )
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/workspaces/:id/lake/tables", get(list_lake))
        .route("/api/workspaces/:id/lake/imports", post(import_lake))
        .route(
            "/api/workspaces/:id/lake/create-from-query",
            post(create_table_from_query),
        )
        .route(
            "/api/workspaces/:id/lake/imports/:job_id",
            get(get_lake_import),
        )
        .route(
            "/api/workspaces/:id/lake/tables/:table_id",
            axum::routing::delete(delete_lake),
        )
        .route(
            "/api/workspaces/:id/lake/tables/:table_id/origin",
            get(get_lake_origin),
        )
        .route(
            "/api/workspaces/:id/lake/refresh-state",
            get(get_refresh_state),
        )
}

pub async fn list_lake(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<LakeTable>>> {
    lake_service(&state)
        .list_tables(workspace_id)
        .await
        .map(Json)
        .map_err(internal_error_string)
}

pub async fn import_lake(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateLakeImportReq>,
) -> ApiResult<(StatusCode, Json<LakeImportJob>)> {
    lake_service(&state)
        .start_lake_import(workspace_id, payload.raw_file_ids, payload.table_names)
        .await
        .map(|job| (StatusCode::ACCEPTED, Json(job)))
        .map_err(|err| {
            if err.contains("Select at least one")
                || err.contains("valid")
                || err.contains("invalid")
            {
                (StatusCode::BAD_REQUEST, err)
            } else if err.contains("not found") {
                (StatusCode::NOT_FOUND, err)
            } else if err.contains("Unable to start lake import") {
                (StatusCode::SERVICE_UNAVAILABLE, err)
            } else {
                internal_error_string(err)
            }
        })
}

pub async fn get_lake_import(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<LakeImportJob>> {
    state
        .lake_job_repo
        .get_lake_import_job(workspace_id, job_id)
        .await
        .map_err(internal_error_string)?
        .map(Json)
        .ok_or((
            StatusCode::NOT_FOUND,
            "Lake import job not found".to_string(),
        ))
}

pub async fn delete_lake(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, table_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    lake_service(&state)
        .delete_table_and_drop_catalog(workspace_id, table_id)
        .await
        .map_err(|err| {
            if err.contains("not found") {
                (StatusCode::NOT_FOUND, err)
            } else {
                internal_error_string(err)
            }
        })?
        .map_err(|err| (StatusCode::CONFLICT, err))?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_lake_origin(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, table_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<LakeTableOrigin>> {
    lake_service(&state)
        .get_table_origin(workspace_id, table_id)
        .await
        .map_err(internal_error_string)?
        .map(Json)
        .ok_or((
            StatusCode::NOT_FOUND,
            "Lake table origin not found".to_string(),
        ))
}

pub async fn get_refresh_state(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<EnvironmentLakeRefreshState>>> {
    state
        .workspace_lake_refresh_repo
        .list_applied_revisions(workspace_id)
        .await
        .map(Json)
        .map_err(internal_error_string)
}

pub async fn create_table_from_query(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateLakeTableFromQueryReq>,
) -> ApiResult<Json<CreateLakeTableFromQueryRes>> {
    let execution = state
        .lake_repo
        .get_completed_query_execution_info(workspace_id, payload.execution_id)
        .await
        .map_err(internal_error_string)?;

    let (_sql_query, status, purpose, environment_id) = execution.ok_or((
        StatusCode::NOT_FOUND,
        "Completed query execution not found".to_string(),
    ))?;
    if status != "COMPLETED" || purpose != "EDITOR" {
        return Err((
            StatusCode::CONFLICT,
            "Only a completed editor query can be saved as a table".to_string(),
        ));
    }
    let environment_id = environment_id.ok_or((
        StatusCode::CONFLICT,
        "The completed query has no data environment".to_string(),
    ))?;
    let environment = state
        .environment_repo
        .find(workspace_id, environment_id)
        .await
        .map_err(internal_error_string)?
        .ok_or((
            StatusCode::NOT_FOUND,
            "The query data environment no longer exists".to_string(),
        ))?;
    let db_path = environment
        .config
        .get("db_path")
        .and_then(|value| value.as_str())
        .ok_or((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Environment database path is not configured".to_string(),
        ))?
        .to_string();

    let target_dataset = if let Some(dataset_id) = payload.dataset_id {
        Some(
            state
                .dataset_repo
                .find(workspace_id, dataset_id)
                .await
                .map_err(internal_error_string)?
                .ok_or((StatusCode::NOT_FOUND, "Dataset not found".to_string()))?,
        )
    } else {
        None
    };

    let lake_table = lake_service(&state)
        .create_lake_table_from_query(
            workspace_id,
            payload.name,
            payload.execution_id,
            environment.provider_type,
            db_path,
        )
        .await
        .map_err(|err| {
            if err.contains("already exists") {
                (StatusCode::CONFLICT, err)
            } else if err.contains("not found") {
                (StatusCode::NOT_FOUND, err)
            } else if err.contains("Only a completed") || err.contains("has no data environment") {
                (StatusCode::CONFLICT, err)
            } else if err.contains("valid") || err.contains("invalid") {
                (StatusCode::BAD_REQUEST, err)
            } else {
                internal_error_string(err)
            }
        })?;

    let reconciliation_job = if let Some(mut dataset) = target_dataset {
        dataset.table_ids.push(lake_table.id);
        let dataset_service = crate::application::DatasetApplicationService::with_launcher(
            state.dataset_repo.clone(),
            state.lake_repo.clone(),
            state.dataset_job_repo.clone(),
            Arc::new(state.temporal.clone()),
        );
        match dataset_service
            .update_dataset(
                workspace_id,
                dataset.id,
                dataset.description,
                dataset.table_ids,
            )
            .await
        {
            Ok(job) => Some(job),
            Err(error) => return Err((StatusCode::SERVICE_UNAVAILABLE, error)),
        }
    } else {
        None
    };

    Ok(Json(CreateLakeTableFromQueryRes {
        lake_table,
        reconciliation_job,
    }))
}
