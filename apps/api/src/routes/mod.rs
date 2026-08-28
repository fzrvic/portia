mod datasets;
mod dbt;
mod environments;
mod error;
mod executions;
pub(crate) mod lake;
mod raw;
mod workspaces;

pub use error::{
    bad, bad_request, internal, internal_error, internal_error_string, io, kaggle_error, service,
    service_error,
};
pub use error::{ApiError, ApiResult};

use std::sync::Arc;

use axum::{
    extract::DefaultBodyLimit, http::StatusCode, response::IntoResponse, routing::get, Json, Router,
};
use tower_http::cors::{Any, CorsLayer};
use uuid::Uuid;

use crate::{
    application::ports::dataset::DatasetReconciliationJobRecord as DatasetReconciliationJob,
    AppState,
};

pub fn router(state: Arc<AppState>) -> Router {
    let rest = Router::new()
        .route("/metrics", get(metrics))
        .merge(workspaces::router())
        .merge(raw::router())
        .merge(lake::router())
        .merge(datasets::router())
        .merge(dbt::router())
        .merge(environments::router())
        .merge(executions::router())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .layer(DefaultBodyLimit::max(
            crate::infrastructure::storage::raw::MAX_UPLOAD_BYTES + 1024 * 1024,
        ))
        .with_state(state.clone());
    let app = match crate::mcp::router(state) {
        Some(mcp) => rest.merge(mcp),
        None => rest,
    };
    app.layer(axum::middleware::from_fn(
        crate::infrastructure::observability::record_http_request,
    ))
}

async fn metrics() -> impl IntoResponse {
    crate::infrastructure::observability::encode()
}

pub fn valid_name(value: String) -> Result<String, crate::routes::ApiError> {
    crate::domain::datasets::validate_name(&value).map_err(bad)
}

pub async fn start_reconciliation(
    state: &AppState,
    workspace_id: Uuid,
    dataset_id: Uuid,
    operation: &str,
    name: Option<String>,
    description: Option<String>,
    table_ids: Vec<Uuid>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    let service = crate::application::DatasetApplicationService::new(
        state.dataset_repo.clone(),
        state.lake_repo.clone(),
        state.dataset_job_repo.clone(),
    );

    let job = match operation {
        "CREATE" => {
            let n = name.ok_or((
                StatusCode::BAD_REQUEST,
                "Dataset name is required".to_string(),
            ))?;
            service
                .prepare_create_reconciliation(workspace_id, n, description, table_ids)
                .await
                .map_err(|err| {
                    if err.contains("already exists") {
                        (StatusCode::CONFLICT, err)
                    } else if err.contains("valid") || err.contains("invalid") {
                        (StatusCode::BAD_REQUEST, err)
                    } else {
                        internal_error_string(err)
                    }
                })?
        }
        "UPDATE" => service
            .prepare_update_reconciliation(workspace_id, dataset_id, description, table_ids)
            .await
            .map_err(|err| {
                if err.contains("not found") {
                    (StatusCode::NOT_FOUND, err)
                } else if err.contains("valid") || err.contains("invalid") {
                    (StatusCode::BAD_REQUEST, err)
                } else {
                    internal_error_string(err)
                }
            })?,
        "DELETE" => service
            .prepare_delete_reconciliation(workspace_id, dataset_id)
            .await
            .map_err(|err| {
                if err.contains("not found") {
                    (StatusCode::NOT_FOUND, err)
                } else {
                    internal_error_string(err)
                }
            })?,
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("Invalid operation: {operation}"),
            ))
        }
    };

    if let Err(error) = state
        .temporal
        .start_dataset_reconciliation(
            crate::workflows::dataset_reconciliation::DatasetReconciliationInput {
                job_id: job.id,
                workspace_id,
            },
        )
        .await
    {
        let _ = state
            .dataset_job_repo
            .fail_reconciliation_job(job.id, &error.to_string())
            .await
            .map_err(internal_error_string);
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start dataset reconciliation: {error}"),
        ));
    }
    Ok((StatusCode::ACCEPTED, Json(job)))
}
