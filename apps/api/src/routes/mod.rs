mod error;
mod datasets;
mod environments;
mod executions;
mod repository;
mod workspaces;

pub use error::{ApiError, ApiResult};
pub use error::{
    bad, bad_request, internal, internal_error, internal_error_string, io, kaggle_error, service,
    service_error,
};

use std::sync::Arc;

use axum::{extract::DefaultBodyLimit, Router};
use tower_http::cors::{Any, CorsLayer};

use crate::AppState;

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .merge(workspaces::router())
        .merge(datasets::router())
        .merge(repository::router())
        .merge(environments::router())
        .merge(executions::router())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .layer(DefaultBodyLimit::max(
            crate::services::dataset_repository::MAX_UPLOAD_BYTES + 1024 * 1024,
        ))
        .with_state(state)
}
