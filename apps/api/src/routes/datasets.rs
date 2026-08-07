use std::sync::Arc;

use axum::{
    extract::{Multipart, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::{
    models::{
        CreateDatasetReq, CreateKaggleImportReq, Dataset, DatasetImportJob, ImportDatasetReq,
        KaggleSearchResult, UpdateDatasetReq,
    },
    services::{dataset as dataset_service, dataset_repository},
    AppState,
};

use super::{
    bad_request, internal_error, internal_error_string, kaggle_error, service_error, ApiError,
    ApiResult,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/datasets/:dataset_id/download",
            get(download),
        )
        .route(
            "/api/workspaces/:id/datasets",
            get(list).post(create),
        )
        .route(
            "/api/workspaces/:id/datasets/import",
            post(import),
        )
        .route(
            "/api/workspaces/:id/datasets/upload",
            post(upload),
        )
        .route(
            "/api/workspaces/:id/datasets/kaggle/search",
            get(search_kaggle),
        )
        .route(
            "/api/workspaces/:id/datasets/kaggle/import-jobs",
            post(create_kaggle_import),
        )
        .route(
            "/api/workspaces/:id/datasets/kaggle/import-jobs/:job_id",
            get(get_kaggle_import),
        )
        .route(
            "/api/workspaces/:id/datasets/:dataset_id",
            axum::routing::patch(update).delete(delete),
        )
}

pub async fn list(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Dataset>>> {
    dataset_service::list(&state.pool, workspace_id)
        .await
        .map(Json)
        .map_err(internal_error)
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateDatasetReq>,
) -> ApiResult<Json<Dataset>> {
    dataset_service::create(&state.pool, workspace_id, payload)
        .await
        .map(Json)
        .map_err(internal_error)
}

pub async fn import(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<ImportDatasetReq>,
) -> ApiResult<Json<Dataset>> {
    let name = validate_name(payload.name)?;
    let template = crate::services::data_loader::template_path(&payload.template_id).ok_or((
        StatusCode::NOT_FOUND,
        "Bundled dataset template not found".to_string(),
    ))?;
    let source = format!("builtin:{}", payload.template_id);
    let exists = dataset_service::exists_by_uri(&state.pool, workspace_id, &source)
        .await
        .map_err(internal_error)?;
    if exists {
        return Err((
            StatusCode::CONFLICT,
            "Bundled dataset is already in this repository".to_string(),
        ));
    }
    let table_count = dataset_repository::inspect_sqlite_async(template)
        .await
        .map_err(service_error)?;
    insert_dataset(
        &state,
        workspace_id,
        Uuid::new_v4(),
        name,
        payload.description,
        source,
        table_count,
    )
    .await
    .map(Json)
}

pub async fn upload(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    mut multipart: Multipart,
) -> ApiResult<Json<Dataset>> {
    let dataset_id = Uuid::new_v4();
    let target = dataset_repository::upload_path(dataset_id);
    let temporary = target.with_extension("sqlite.upload");
    let mut name = None;
    let mut description = None;
    let mut uploaded = false;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| bad_request(error.to_string()))?
    {
        match field.name() {
            Some("name") => {
                name = Some(
                    field
                        .text()
                        .await
                        .map_err(|error| bad_request(error.to_string()))?,
                )
            }
            Some("description") => {
                description = Some(
                    field
                        .text()
                        .await
                        .map_err(|error| bad_request(error.to_string()))?,
                )
            }
            Some("file") if !uploaded => {
                let parent = target
                    .parent()
                    .ok_or_else(|| service_error("Upload path is invalid".to_string()))?;
                tokio::fs::create_dir_all(parent)
                    .await
                    .map_err(|error| internal_error_string(error.to_string()))?;
                let mut file = tokio::fs::File::create(&temporary)
                    .await
                    .map_err(|error| internal_error_string(error.to_string()))?;
                let mut size = 0usize;
                let mut field = field;
                while let Some(chunk) = field
                    .chunk()
                    .await
                    .map_err(|error| bad_request(error.to_string()))?
                {
                    size += chunk.len();
                    if size > dataset_repository::MAX_UPLOAD_BYTES {
                        let _ = tokio::fs::remove_file(&temporary).await;
                        return Err(bad_request(
                            "SQLite upload must be 50 MB or smaller".to_string(),
                        ));
                    }
                    file.write_all(&chunk)
                        .await
                        .map_err(|error| internal_error_string(error.to_string()))?;
                }
                file.flush()
                    .await
                    .map_err(|error| internal_error_string(error.to_string()))?;
                uploaded = true;
            }
            _ => {}
        }
    }

    if !uploaded {
        return Err(bad_request(
            "Choose a SQLite database file to upload".to_string(),
        ));
    }
    let display_name = match name {
        Some(name) => match validate_name(name) {
            Ok(name) => name,
            Err(error) => {
                let _ = tokio::fs::remove_file(&temporary).await;
                return Err(error);
            }
        },
        None => "Uploaded SQLite dataset".to_string(),
    };
    let table_count = match dataset_repository::inspect_sqlite_async(temporary.clone()).await {
        Ok(table_count) => table_count,
        Err(error) => {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(bad_request(error));
        }
    };
    tokio::fs::rename(&temporary, &target)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?;

    match insert_dataset(
        &state,
        workspace_id,
        dataset_id,
        display_name,
        description,
        dataset_repository::upload_reference(dataset_id),
        table_count,
    )
    .await
    {
        Ok(dataset) => Ok(Json(dataset)),
        Err(error) => {
            let _ = tokio::fs::remove_file(&target).await;
            Err(error)
        }
    }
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
    let name = validate_name(payload.name.unwrap_or(default_name))?;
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
        state.kaggle_imports.fail(job.id, &error.to_string())
            .await
            .map_err(internal_error)?;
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
        .map_err(internal_error)?
        .ok_or((
            StatusCode::NOT_FOUND,
            "Kaggle import job not found".to_string(),
        ))?;

    Ok(Json(job))
}

pub async fn update(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, dataset_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<UpdateDatasetReq>,
) -> ApiResult<Json<Dataset>> {
    let name = validate_name(payload.name)?;
    dataset_service::update(&state.pool, workspace_id, dataset_id, name, payload.description)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "Dataset not found".to_string()))
}

pub async fn delete(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, dataset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let dataset = dataset_service::delete(&state.pool, workspace_id, dataset_id)
        .await
        .map_err(internal_error)?
        .ok_or((StatusCode::NOT_FOUND, "Dataset not found".to_string()))?;

    dataset_repository::remove_upload(&dataset)
        .await
        .map_err(service_error)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn download(Path(dataset_id): Path<String>) -> ApiResult<impl IntoResponse> {
    let bytes = crate::services::data_loader::read_template(dataset_id.clone())
        .await
        .map_err(|error| {
            let status = if error.contains("not found") || error == "Invalid dataset identifier" {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            (status, error)
        })?;
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/x-sqlite3"),
    );
    if let Ok(value) =
        HeaderValue::from_str(&format!("attachment; filename=\"{dataset_id}.sqlite\""))
    {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok((headers, bytes))
}

async fn insert_dataset(
    state: &AppState,
    workspace_id: Uuid,
    dataset_id: Uuid,
    name: String,
    description: Option<String>,
    uri_or_path: String,
    table_count: i32,
) -> Result<Dataset, (StatusCode, String)> {
    dataset_service::insert(&state.pool, workspace_id, dataset_id, name, description, uri_or_path, table_count)
        .await
        .map_err(internal_error)?
        .ok_or((
            StatusCode::CONFLICT,
            "Workspace has no backend data repository".to_string(),
        ))
}

fn validate_name(name: String) -> Result<String, ApiError> {
    dataset_service::validate_name(&name).map_err(bad_request)
}
