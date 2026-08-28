use axum::{
    extract::{Multipart, Path, Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use super::valid_name;
use crate::{
    application::{
        ports::{
            google_drive_job::GoogleDriveImportJobRecord as GoogleDriveImportJob,
            raw::{RawAssetRecord as RawAsset, RawFileRecord as RawFile},
            raw_job::DatasetImportJobRecord as DatasetImportJob,
        },
        RawAssetApplicationService,
    },
    infrastructure::{imports::kaggle::KaggleSearchResult, storage::raw},
    routes::{bad, bad_request, internal_error_string, io, kaggle_error, service, ApiResult},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct CreateKaggleImportReq {
    pub dataset_ref: String,
    pub file_name: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub terms_acknowledged: bool,
}

fn raw_service(state: &AppState) -> RawAssetApplicationService {
    RawAssetApplicationService::new(state.raw_repo.clone())
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/workspaces/:id/raw", get(list_raw).post(upload_raw))
        .route(
            "/api/workspaces/:id/raw/:asset_id",
            axum::routing::delete(delete_raw),
        )
        .route("/api/workspaces/:id/raw/:asset_id/files", get(raw_files))
        .route("/api/workspaces/:id/raw/kaggle/search", get(search_kaggle))
        .route(
            "/api/workspaces/:id/raw/kaggle/import-jobs",
            axum::routing::post(create_kaggle_import),
        )
        .route(
            "/api/workspaces/:id/raw/kaggle/import-jobs/:job_id",
            get(get_kaggle_import),
        )
        .route(
            "/api/workspaces/:id/raw/google-drive/import-jobs",
            axum::routing::post(create_google_drive_import),
        )
        .route(
            "/api/workspaces/:id/raw/google-drive/import-jobs/:job_id",
            get(get_google_drive_import),
        )
}

pub async fn list_raw(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<RawAsset>>> {
    raw_service(&state)
        .list_assets(workspace_id)
        .await
        .map(Json)
        .map_err(internal_error_string)
}

pub async fn raw_files(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, asset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<RawFile>>> {
    raw_service(&state)
        .list_files(workspace_id, asset_id)
        .await
        .map(Json)
        .map_err(|e| {
            if e.contains("not found") {
                (StatusCode::NOT_FOUND, e)
            } else {
                internal_error_string(e)
            }
        })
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
                crate::domain::raw_assets::safe_file_name(&file_name).map_err(service)?;
                let target = raw::original_path(asset_id, &file_name).map_err(service)?;
                let parent = target.parent().unwrap();
                tokio::fs::create_dir_all(parent).await.map_err(io)?;
                let temporary = target.with_extension("upload");
                let mut output = tokio::fs::File::create(&temporary).await.map_err(io)?;
                let mut size = 0usize;
                let mut field = field;
                while let Some(chunk) = field.chunk().await.map_err(bad)? {
                    size += chunk.len();
                    if size > raw::MAX_UPLOAD_BYTES {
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
    let asset_dir = raw::raw_dir(asset_id);
    let original_path = original.to_string_lossy().to_string();
    let outcome = tokio::task::spawn_blocking(move || raw::unpack_or_copy(asset_id, &original))
        .await
        .map_err(|e| service(e.to_string()))?;
    if let Err(error) = outcome {
        let _ = tokio::fs::remove_dir_all(&asset_dir).await;
        return Err(service(error));
    }

    let files = tokio::task::spawn_blocking(move || raw::discover_raw_files(asset_id))
        .await
        .map_err(|e| service(e.to_string()))?
        .map_err(service)?;

    let asset = raw_service(&state)
        .create_raw_asset(
            asset_id,
            workspace_id,
            display_name,
            description.filter(|s| !s.trim().is_empty()),
            "UPLOAD",
            original_path,
            serde_json::json!({}),
            files,
        )
        .await
        .map_err(internal_error_string)?;
    raw::upload_asset(asset_id).await.map_err(service)?;
    tokio::fs::remove_dir_all(raw::raw_dir(asset_id))
        .await
        .map_err(io)?;

    Ok(Json(asset))
}

pub async fn delete_raw(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, asset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    ensure_asset(&state, workspace_id, asset_id).await?;
    state
        .raw_repo
        .delete_raw_asset(workspace_id, asset_id)
        .await
        .map_err(internal_error_string)?
        .map_err(|err| (StatusCode::CONFLICT, err))?;
    raw::delete_asset(asset_id).await.map_err(service)?;

    tokio::fs::remove_dir_all(raw::raw_dir(asset_id))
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

async fn ensure_asset(state: &AppState, workspace_id: Uuid, asset_id: Uuid) -> ApiResult<RawAsset> {
    raw_service(state)
        .ensure_asset(workspace_id, asset_id)
        .await
        .map_err(|e| {
            if e.contains("not found") {
                (StatusCode::NOT_FOUND, e)
            } else {
                internal_error_string(e)
            }
        })
}

#[derive(serde::Deserialize)]
pub struct KaggleSearchQuery {
    #[serde(alias = "title")]
    query: String,
}

pub async fn search_kaggle(
    State(state): State<Arc<AppState>>,
    Path(_workspace_id): Path<Uuid>,
    Query(query): Query<KaggleSearchQuery>,
) -> ApiResult<Json<Vec<KaggleSearchResult>>> {
    if !state.kaggle_imports.configured() {
        return Err((
            StatusCode::NOT_IMPLEMENTED,
            "Kaggle search is not configured".to_string(),
        ));
    }
    let query_text = query.query.trim();
    if query_text.len() < 2 {
        return Err(bad_request(
            "Search query must be at least two characters".to_string(),
        ));
    }
    state
        .kaggle_imports
        .search(query_text)
        .await
        .map(Json)
        .map_err(kaggle_error)
}

pub async fn create_kaggle_import(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateKaggleImportReq>,
) -> ApiResult<(StatusCode, Json<DatasetImportJob>)> {
    if !state.kaggle_imports.configured() {
        return Err((
            StatusCode::NOT_IMPLEMENTED,
            "Kaggle search is not configured".to_string(),
        ));
    }
    if !payload.terms_acknowledged {
        return Err(bad_request(
            "Confirm that you have reviewed the Kaggle source and license before importing"
                .to_string(),
        ));
    }
    let default_name = payload
        .file_name
        .rsplit_once('.')
        .map(|(name, _)| name)
        .unwrap_or(&payload.file_name)
        .to_string();
    let name = valid_name(payload.name.unwrap_or(default_name))?;
    let job = state
        .kaggle_imports
        .submit(
            workspace_id,
            payload.dataset_ref,
            payload.file_name,
            name,
            payload.description,
        )
        .await
        .map_err(kaggle_error)?;

    let input = crate::workflows::kaggle_import::KaggleImportInput {
        workspace_id,
        job_id: job.id,
        dataset_ref: job.dataset_ref.clone(),
        file_name: job.file_name.clone(),
        display_name: job.display_name.clone(),
        description: job.description.clone(),
        source_metadata: job.source_metadata.clone(),
        max_bytes: job.max_bytes as u64,
    };
    if let Err(error) = state.temporal.start_kaggle_import(input).await {
        state
            .kaggle_imports
            .fail(job.id, &error.to_string())
            .await
            .map_err(internal_error_string)?;
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start Kaggle import: {error}"),
        ));
    }

    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn get_kaggle_import(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DatasetImportJob>> {
    let job = state
        .kaggle_imports
        .get(workspace_id, job_id)
        .await
        .map_err(internal_error_string)?
        .ok_or((
            StatusCode::NOT_FOUND,
            "Kaggle import job not found".to_string(),
        ))?;

    Ok(Json(job))
}

#[derive(serde::Deserialize)]
pub struct CreateGoogleDriveImportReq {
    pub file_id: String,
    pub file_name: String,
    pub name: Option<String>,
    pub description: Option<String>,
}

pub async fn create_google_drive_import(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateGoogleDriveImportReq>,
) -> ApiResult<(StatusCode, Json<GoogleDriveImportJob>)> {
    if !state.google_drive_imports.configured() {
        return Err((
            StatusCode::NOT_IMPLEMENTED,
            "Google Drive import is not configured".to_string(),
        ));
    }
    let default_name = payload
        .file_name
        .rsplit_once('.')
        .map(|(name, _)| name)
        .unwrap_or(&payload.file_name)
        .to_string();
    let name = valid_name(payload.name.unwrap_or(default_name))?;
    let job = state
        .google_drive_imports
        .submit(workspace_id, payload.file_id, name, payload.description)
        .await
        .map_err(bad)?;

    let input = crate::workflows::google_drive_import::GoogleDriveImportInput {
        workspace_id,
        job_id: job.id,
        file_id: job.file_id.clone(),
        file_name: job.file_name.clone(),
        display_name: job.display_name.clone(),
        description: job.description.clone(),
        source_metadata: job.source_metadata.clone(),
        max_bytes: job.max_bytes as u64,
    };
    if let Err(error) = state.temporal.start_google_drive_import(input).await {
        state
            .google_drive_imports
            .fail(job.id, &error.to_string())
            .await
            .map_err(internal_error_string)?;
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start Google Drive import: {error}"),
        ));
    }

    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn get_google_drive_import(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<GoogleDriveImportJob>> {
    let job = state
        .google_drive_imports
        .get(workspace_id, job_id)
        .await
        .map_err(internal_error_string)?
        .ok_or((
            StatusCode::NOT_FOUND,
            "Google Drive import job not found".to_string(),
        ))?;

    Ok(Json(job))
}
