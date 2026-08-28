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
    if operation != "DELETE" && !table_ids.is_empty() {
        let exists = state
            .lake_repo
            .verify_lake_tables_exist(workspace_id, &table_ids)
            .await
            .map_err(internal_error_string)?;
        if !exists {
            return Err((
                StatusCode::BAD_REQUEST,
                "Select valid lake tables".to_string(),
            ));
        }
    }
    let id = Uuid::new_v4();
    let workflow_id = format!("dataset-reconciliation-{id}");
    let job = state
        .dataset_job_repo
        .create_reconciliation_job(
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
        .map_err(internal_error_string)?;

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
        let _ = state
            .dataset_job_repo
            .fail_reconciliation_job(id, &error.to_string())
            .await
            .map_err(internal_error_string);
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start dataset reconciliation: {error}"),
        ));
    }
    Ok((StatusCode::ACCEPTED, Json(job)))
}
