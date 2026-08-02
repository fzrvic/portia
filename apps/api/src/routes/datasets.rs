use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::IntoResponse,
    Json,
};
use uuid::Uuid;

use crate::{
    models::{CreateDatasetReq, Dataset},
    services::data_loader,
    AppState,
};

use super::ApiResult;

pub async fn list(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Dataset>>> {
    sqlx::query_as::<_, Dataset>(
        "SELECT * FROM datasets WHERE workspace_id = $1 ORDER BY created_at DESC",
    )
    .bind(workspace_id)
    .fetch_all(&state.pool)
    .await
    .map(Json)
    .map_err(internal_error)
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateDatasetReq>,
) -> ApiResult<Json<Dataset>> {
    sqlx::query_as::<_, Dataset>(
        "INSERT INTO datasets (workspace_id, storage_id, name, source_type, uri_or_path, table_count) VALUES ($1, $2, $3, $4, $5, $6) RETURNING *",
    )
    .bind(workspace_id)
    .bind(payload.storage_id)
    .bind(payload.name)
    .bind(payload.source_type)
    .bind(payload.uri_or_path)
    .bind(payload.table_count.unwrap_or(0))
    .fetch_one(&state.pool)
    .await
    .map(Json)
    .map_err(internal_error)
}

pub async fn download(Path(dataset_id): Path<String>) -> ApiResult<impl IntoResponse> {
    let bytes = data_loader::read_template(dataset_id.clone())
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

fn internal_error(error: sqlx::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}
