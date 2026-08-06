use std::sync::Arc;
use axum::{
    extract::{Multipart, Path, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::{
    models::{RawAsset, RawFile},
    routes::{bad, internal, io, service, ApiResult},
    services::repository,
    AppState,
};
use super::valid_name;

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
        "UPLOAD",
        original_path,
        serde_json::json!({}),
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

async fn ensure_asset(state: &AppState, workspace_id: Uuid, asset_id: Uuid) -> ApiResult<RawAsset> {
    repository::find_raw_asset(&state.pool, workspace_id, asset_id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "Raw asset not found".to_string()))
}
