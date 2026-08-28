use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use super::{start_reconciliation, valid_name};
use crate::{
    application::{
        ports::{
            dataset::DatasetReconciliationJobRecord as DatasetReconciliationJob,
            lake::{
                LakeImportJobRecord as LakeImportJob, LakeTableOriginRecord as LakeTableOrigin,
                LakeTableRecord as LakeTable,
            },
            raw::RawFileRecord as RawFile,
            workspace_lake_refresh::{EnvironmentLakeRefreshState, WorkspaceLakeRefreshRepository},
        },
        LakeApplicationService,
    },
    infrastructure::{duckdb::lake, storage::raw},
    routes::{internal_error_string, io, service, ApiResult},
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
    LakeApplicationService::new(state.lake_repo.clone())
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
    if payload.raw_file_ids.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Select at least one raw file".to_string(),
        ));
    }
    let files = state
        .raw_repo
        .get_raw_files_by_ids(workspace_id, &payload.raw_file_ids)
        .await
        .map_err(internal_error_string)?;

    if files.len() != payload.raw_file_ids.len() {
        return Err((
            StatusCode::NOT_FOUND,
            "A selected raw file was not found".to_string(),
        ));
    }
    let mut table_names = std::collections::HashMap::new();
    for file in files {
        let default_name = std::path::Path::new(&file.relative_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("table")
            .to_string();
        let requested_name = valid_name(
            payload
                .table_names
                .get(&file.id)
                .cloned()
                .unwrap_or(default_name),
        )?;
        table_names.insert(file.id, requested_name);
    }
    let job_id = Uuid::new_v4();
    let workflow_id = format!("lake-import-{job_id}");

    let job = state
        .lake_job_repo
        .create_lake_import_job(
            job_id,
            workspace_id,
            workflow_id.clone(),
            payload.raw_file_ids.clone(),
            table_names,
        )
        .await
        .map_err(internal_error_string)?;

    let input = crate::workflows::lake_ingestion::LakeIngestionInput {
        job_id,
        workspace_id,
    };
    if let Err(error) = state.temporal.start_lake_ingestion(input).await {
        state
            .lake_job_repo
            .fail_lake_import_job(job_id, &error.to_string())
            .await
            .map_err(internal_error_string)?;
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start lake import: {error}"),
        ));
    }
    Ok((StatusCode::ACCEPTED, Json(job)))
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
    let table = find_lake(&state, workspace_id, table_id).await?;
    lake_service(&state)
        .delete_table(workspace_id, table_id)
        .await
        .map_err(internal_error_string)?
        .map_err(|err| (StatusCode::CONFLICT, err))?;

    let path_name = table.name.clone();
    tokio::task::spawn_blocking(move || lake::drop_lake_table(workspace_id, &path_name))
        .await
        .map_err(|e| service(e.to_string()))?
        .map_err(service)?;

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
    crate::infrastructure::postgres::PostgresWorkspaceLakeRefreshRepository::new(state.pool.clone())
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
    let requested_name = valid_name(payload.name)?;
    let table_name =
        crate::domain::lake::normalized_table_name(&requested_name).map_err(service)?;

    let execution = state
        .lake_repo
        .get_completed_query_execution_info(workspace_id, payload.execution_id)
        .await
        .map_err(internal_error_string)?;

    let (sql_query, status, purpose, environment_id) = execution.ok_or((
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

    let name_exists = state
        .lake_repo
        .lake_table_name_exists(workspace_id, &table_name)
        .await
        .map_err(internal_error_string)?;

    if name_exists {
        return Err((
            StatusCode::CONFLICT,
            format!("Lake table '{table_name}' already exists"),
        ));
    }

    let asset_id = Uuid::new_v4();
    let file_id = Uuid::new_v4();
    let raw_dir = raw::raw_dir(asset_id);
    let parquet_filename = format!("{table_name}.parquet");
    crate::domain::raw_assets::safe_file_name(&parquet_filename).map_err(service)?;
    let parquet_path = raw_dir.join("files").join(&parquet_filename);
    let parquet_path_str = parquet_path.to_string_lossy().to_string();
    let export_provider = environment.provider_type.clone();
    let export_db_path = std::path::PathBuf::from(db_path);
    let export_sql = sql_query.clone();
    let export_path = parquet_path.clone();
    let export_result = tokio::task::spawn_blocking(move || {
        lake::export_query_to_parquet(&export_provider, &export_db_path, &export_sql, &export_path)
    })
    .await
    .map_err(|e| service(e.to_string()))?;
    if let Err(error) = export_result {
        let _ = tokio::fs::remove_dir_all(&raw_dir).await;
        return Err(service(error));
    }

    let metadata = match tokio::fs::metadata(&parquet_path).await {
        Ok(metadata) => metadata,
        Err(error) => {
            let _ = tokio::fs::remove_dir_all(&raw_dir).await;
            return Err(io(error));
        }
    };
    let file_size = metadata.len() as i64;
    let creation: ApiResult<LakeTable> = async {
        let files_for_discover = RawFile {
            id: file_id,
            raw_asset_id: asset_id,
            relative_path: parquet_filename.clone(),
            format: "PARQUET".to_string(),
            size_bytes: file_size,
            created_at: chrono::Utc::now(),
        };
        let import_name = table_name.clone();
        let imported = tokio::task::spawn_blocking(move || {
            lake::import_file(workspace_id, &files_for_discover, &import_name)
        })
        .await
        .map_err(|e| service(e.to_string()))?
        .map_err(service)?;
        let (_name, row_count, schema_json, source_table_name) =
            imported.into_iter().next().ok_or_else(|| {
                service("Failed to generate lake table from query parquet file".to_string())
            })?;

        let lake_table = state
            .lake_repo
            .create_lake_table_from_query_parquet(
                workspace_id,
                asset_id,
                file_id,
                table_name.clone(),
                parquet_path_str,
                payload.execution_id,
                file_size,
                source_table_name,
                row_count,
                schema_json,
            )
            .await
            .map_err(internal_error_string)?;
        raw::upload_asset(asset_id).await.map_err(service)?;
        tokio::fs::remove_dir_all(&raw_dir).await.map_err(io)?;
        Ok(lake_table)
    }
    .await;
    let lake_table = match creation {
        Ok(lake_table) => lake_table,
        Err(error) => {
            cleanup_created_query_table(&state, workspace_id, asset_id, &table_name, &raw_dir)
                .await;
            return Err(error);
        }
    };

    let reconciliation_job = if let Some(mut dataset) = target_dataset {
        dataset.table_ids.push(lake_table.id);
        match start_reconciliation(
            &state,
            workspace_id,
            dataset.id,
            "UPDATE",
            Some(dataset.name),
            dataset.description,
            dataset.table_ids,
        )
        .await
        {
            Ok((_, job)) => Some(job.0),
            Err(error) => {
                cleanup_created_query_table(&state, workspace_id, asset_id, &table_name, &raw_dir)
                    .await;
                return Err(error);
            }
        }
    } else {
        None
    };

    Ok(Json(CreateLakeTableFromQueryRes {
        lake_table,
        reconciliation_job,
    }))
}

async fn cleanup_created_query_table(
    state: &AppState,
    workspace_id: Uuid,
    asset_id: Uuid,
    table_name: &str,
    raw_dir: &std::path::Path,
) {
    let cleanup_name = table_name.to_string();
    let _ = tokio::task::spawn_blocking(move || lake::drop_lake_table(workspace_id, &cleanup_name))
        .await;
    let _ = lake_service(state)
        .cleanup_query_table(workspace_id, asset_id, table_name)
        .await;
    let _ = tokio::fs::remove_dir_all(raw_dir).await;
}

async fn find_lake(state: &AppState, workspace_id: Uuid, table_id: Uuid) -> ApiResult<LakeTable> {
    lake_service(state)
        .ensure_table(workspace_id, table_id)
        .await
        .map_err(|e| {
            if e.contains("not found") {
                (StatusCode::NOT_FOUND, e)
            } else {
                internal_error_string(e)
            }
        })
}
