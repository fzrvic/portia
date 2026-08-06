use std::sync::Arc;

use axum::{
    extract::{Multipart, Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use super::{bad, internal, io, service, ApiResult};
use crate::{
    models::{
        CreateLakeImportReq, CreateRepositoryDatasetReq, DatasetReconciliationJob, LakeImportJob,
        LakeTable, RawAsset, RawFile, RepositoryDataset, UpdateRepositoryDatasetReq,
    },
    services::repository,
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/workspaces/:id/repository/raw",
            get(list_raw).post(upload_raw),
        )
        .route(
            "/api/workspaces/:id/repository/raw/:asset_id",
            axum::routing::delete(delete_raw),
        )
        .route(
            "/api/workspaces/:id/repository/raw/:asset_id/files",
            get(raw_files),
        )
        .route(
            "/api/workspaces/:id/repository/lake/tables",
            get(list_lake),
        )
        .route(
            "/api/workspaces/:id/repository/lake/imports",
            post(import_lake),
        )
        .route(
            "/api/workspaces/:id/repository/lake/create-from-query",
            post(create_table_from_query),
        )
        .route(
            "/api/workspaces/:id/repository/lake/imports/:job_id",
            get(get_lake_import),
        )
        .route(
            "/api/workspaces/:id/repository/lake/tables/:table_id",
            axum::routing::delete(delete_lake),
        )
        .route(
            "/api/workspaces/:id/repository/datasets",
            get(list_repository_datasets).post(create_repository_dataset),
        )
        .route(
            "/api/workspaces/:id/repository/datasets/:dataset_id",
            axum::routing::patch(update_repository_dataset)
                .delete(delete_repository_dataset),
        )
        .route(
            "/api/workspaces/:id/repository/dataset-jobs/:job_id",
            get(get_dataset_reconciliation_job),
        )
}

pub async fn list_raw(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<RawAsset>>> {
    repository::list_assets(&state.pool, workspace_id)
        .await
        .map(Json)
        .map_err(internal)
}

pub async fn raw_files(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, asset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<RawFile>>> {
    ensure_asset(&state, workspace_id, asset_id).await?;
    repository::list_files(&state.pool, asset_id)
        .await
        .map(Json)
        .map_err(internal)
}

pub async fn upload_raw(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    mut multipart: Multipart,
) -> ApiResult<Json<RawAsset>> {
    let asset_id = Uuid::new_v4();
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut uploaded: Option<(String, std::path::PathBuf)> = None;
    while let Some(field) = multipart.next_field().await.map_err(bad)? {
        match field.name() {
            Some("name") => name = Some(field.text().await.map_err(bad)?),
            Some("description") => description = Some(field.text().await.map_err(bad)?),
            Some("file") if uploaded.is_none() => {
                let file_name = field
                    .file_name()
                    .ok_or_else(|| {
                        (
                            StatusCode::BAD_REQUEST,
                            "Raw upload needs a file name".to_string(),
                        )
                    })?
                    .to_string();
                repository::safe_name(&file_name).map_err(service)?;
                let target = repository::original_path(asset_id, &file_name).map_err(service)?;
                let parent = target.parent().unwrap();
                tokio::fs::create_dir_all(parent).await.map_err(io)?;
                let temporary = target.with_extension("upload");
                let mut output = tokio::fs::File::create(&temporary).await.map_err(io)?;
                let mut size = 0usize;
                let mut field = field;
                while let Some(chunk) = field.chunk().await.map_err(bad)? {
                    size += chunk.len();
                    if size > repository::MAX_UPLOAD_BYTES {
                        let _ = tokio::fs::remove_file(&temporary).await;
                        return Err((
                            StatusCode::BAD_REQUEST,
                            "Raw upload exceeds 1 GiB".to_string(),
                        ));
                    }
                    output.write_all(&chunk).await.map_err(io)?;
                }
                output.flush().await.map_err(io)?;
                tokio::fs::rename(&temporary, &target).await.map_err(io)?;
                uploaded = Some((file_name, target));
            }
            _ => {}
        }
    }
    let (file_name, original) = uploaded.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "Choose a raw data file or ZIP archive".to_string(),
        )
    })?;
    let display_name = valid_name(name.unwrap_or_else(|| file_name.clone()))?;
    let asset_dir = repository::raw_dir(asset_id);
    let original_path = original.to_string_lossy().to_string();
    let outcome =
        tokio::task::spawn_blocking(move || repository::unpack_or_copy(asset_id, &original))
            .await
            .map_err(|e| service(e.to_string()))?;
    if let Err(error) = outcome {
        let _ = tokio::fs::remove_dir_all(&asset_dir).await;
        return Err(service(error));
    }

    let files = tokio::task::spawn_blocking(move || repository::discover_raw_files(asset_id))
        .await
        .map_err(|e| service(e.to_string()))?
        .map_err(service)?;

    let asset = repository::create_raw_asset(
        &state.pool,
        asset_id,
        workspace_id,
        display_name,
        description.filter(|s| !s.trim().is_empty()),
        original_path,
        files,
    )
    .await
    .map_err(internal)?;

    Ok(Json(asset))
}

pub async fn delete_raw(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, asset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    ensure_asset(&state, workspace_id, asset_id).await?;
    repository::delete_raw_asset(&state.pool, workspace_id, asset_id)
        .await
        .map_err(internal)?
        .map_err(|err| (StatusCode::CONFLICT, err))?;

    tokio::fs::remove_dir_all(repository::raw_dir(asset_id))
        .await
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                (StatusCode::NO_CONTENT, String::new())
            } else {
                io(e)
            }
        })?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_lake(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<LakeTable>>> {
    repository::list_lake_tables(&state.pool, workspace_id)
        .await
        .map(Json)
        .map_err(internal)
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
    let files = repository::get_raw_files_by_ids(&state.pool, workspace_id, &payload.raw_file_ids)
        .await
        .map_err(internal)?;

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

    let table_names_list = table_names.values().cloned().collect::<Vec<_>>();
    let job = repository::create_lake_import_job(
        &state.pool,
        job_id,
        workspace_id,
        workflow_id.clone(),
        payload.raw_file_ids.clone(),
        table_names_list,
    )
    .await
    .map_err(internal)?;

    let input = crate::workflows::lake_ingestion::LakeIngestionInput {
        job_id,
        workspace_id,
    };
    if let Err(error) = state.temporal.start_lake_ingestion(input).await {
        repository::fail_lake_import_job(&state.pool, job_id, &error.to_string())
            .await
            .map_err(internal)?;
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
    repository::get_lake_import_job(&state.pool, workspace_id, job_id)
        .await
        .map_err(internal)?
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
    repository::delete_lake_table(&state.pool, workspace_id, table_id)
        .await
        .map_err(internal)?
        .map_err(|err| (StatusCode::CONFLICT, err))?;

    let path_name = table.name.clone();
    tokio::task::spawn_blocking(move || repository::drop_lake_table(workspace_id, &path_name))
        .await
        .map_err(|e| service(e.to_string()))?
        .map_err(service)?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_repository_datasets(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<RepositoryDataset>>> {
    repository::list_repository_datasets(&state.pool, workspace_id)
        .await
        .map(Json)
        .map_err(internal)
}

async fn start_reconciliation(
    state: &AppState,
    workspace_id: Uuid,
    dataset_id: Uuid,
    operation: &str,
    name: Option<String>,
    description: Option<String>,
    table_ids: Vec<Uuid>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    if operation != "DELETE" && !table_ids.is_empty() {
        let exists = repository::verify_lake_tables_exist(&state.pool, workspace_id, &table_ids)
            .await
            .map_err(internal)?;
        if !exists {
            return Err((
                StatusCode::BAD_REQUEST,
                "Select valid lake tables".to_string(),
            ));
        }
    }
    let id = Uuid::new_v4();
    let workflow_id = format!("dataset-reconciliation-{id}");
    let job = repository::create_reconciliation_job(
        &state.pool,
        id,
        workspace_id,
        dataset_id,
        operation,
        name,
        description,
        table_ids,
        workflow_id.clone(),
    )
    .await
    .map_err(internal)?;

    if let Err(error) = state
        .temporal
        .start_dataset_reconciliation(
            crate::workflows::dataset_reconciliation::DatasetReconciliationInput {
                job_id: id,
                workspace_id,
            },
        )
        .await
    {
        repository::fail_reconciliation_job(&state.pool, id, &error.to_string())
            .await
            .map_err(internal)?;
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start dataset reconciliation: {error}"),
        ));
    }
    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn create_repository_dataset(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateRepositoryDatasetReq>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    let name = valid_name(payload.name)?;
    let exists_in_repo = repository::repository_dataset_name_exists(&state.pool, workspace_id, &name)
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
    let dataset = repository::find_repository_dataset_with_tables(&state.pool, workspace_id, dataset_id)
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
    let dataset = repository::find_repository_dataset_with_tables(&state.pool, workspace_id, dataset_id)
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
    repository::get_dataset_reconciliation_job(&state.pool, workspace_id, job_id)
        .await
        .map_err(internal)?
        .map(Json)
        .ok_or((
            StatusCode::NOT_FOUND,
            "Dataset reconciliation job not found".to_string(),
        ))
}

pub async fn create_table_from_query(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<crate::models::CreateLakeTableFromQueryReq>,
) -> ApiResult<Json<crate::models::CreateLakeTableFromQueryRes>> {
    let requested_name = valid_name(payload.name)?;
    let table_name = repository::normalized_lake_table_name(&requested_name).map_err(service)?;

    let execution = repository::get_completed_query_execution_info(&state.pool, workspace_id, payload.execution_id)
        .await
        .map_err(internal)?;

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
    let environment = crate::services::environment::find(&state.pool, workspace_id, environment_id)
        .await
        .map_err(internal)?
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
            repository::find_repository_dataset_with_tables(&state.pool, workspace_id, dataset_id)
                .await
                .map_err(internal)?
                .ok_or((StatusCode::NOT_FOUND, "Repository dataset not found".to_string()))?,
        )
    } else {
        None
    };

    let name_exists = repository::lake_table_name_exists(&state.pool, workspace_id, &table_name)
        .await
        .map_err(internal)?;

    if name_exists {
        return Err((
            StatusCode::CONFLICT,
            format!("Lake table '{table_name}' already exists"),
        ));
    }

    let asset_id = Uuid::new_v4();
    let file_id = Uuid::new_v4();
    let raw_dir = repository::raw_dir(asset_id);
    let parquet_filename = format!("{table_name}.parquet");
    repository::safe_name(&parquet_filename).map_err(service)?;
    let parquet_path = raw_dir.join("files").join(&parquet_filename);
    let parquet_path_str = parquet_path.to_string_lossy().to_string();
    let export_provider = environment.provider_type.clone();
    let export_db_path = std::path::PathBuf::from(db_path);
    let export_sql = sql_query.clone();
    let export_path = parquet_path.clone();
    let export_result = tokio::task::spawn_blocking(move || {
        repository::export_query_to_parquet(
            &export_provider,
            &export_db_path,
            &export_sql,
            &export_path,
        )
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
            repository::import_file(workspace_id, &files_for_discover, &import_name)
        })
        .await
        .map_err(|e| service(e.to_string()))?
        .map_err(service)?;
        let (_name, row_count, schema_json, source_table_name) = imported
            .into_iter()
            .next()
            .ok_or_else(|| service("Failed to generate lake table from query parquet file".to_string()))?;

        let lake_table = repository::create_lake_table_from_query_parquet(
            &state.pool,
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
        .map_err(internal)?;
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

    Ok(Json(crate::models::CreateLakeTableFromQueryRes {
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
    let _ = tokio::task::spawn_blocking(move || {
        repository::drop_lake_table(workspace_id, &cleanup_name)
    })
    .await;
    let _ = repository::cleanup_query_table(&state.pool, workspace_id, asset_id, table_name).await;
    let _ = tokio::fs::remove_dir_all(raw_dir).await;
}

async fn ensure_asset(state: &AppState, workspace_id: Uuid, asset_id: Uuid) -> ApiResult<RawAsset> {
    repository::find_raw_asset(&state.pool, workspace_id, asset_id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "Raw asset not found".to_string()))
}

async fn find_lake(state: &AppState, workspace_id: Uuid, table_id: Uuid) -> ApiResult<LakeTable> {
    repository::find_lake_table(&state.pool, workspace_id, table_id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "Lake table not found".to_string()))
}

fn valid_name(value: String) -> Result<String, super::ApiError> {
    repository::validate_repository_dataset_name(&value).map_err(bad)
}
