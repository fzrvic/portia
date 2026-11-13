mod datasets;
mod dbt;
mod environments;
mod error;
mod lake;
mod query_execution;
mod raw_assets;
mod workspaces;

pub use error::{
    bad, bad_request, internal, internal_error, internal_error_string, io, kaggle_error, service,
    service_error,
};
pub use error::{ApiError, ApiResult};

use std::sync::Arc;

use axum::{extract::DefaultBodyLimit, response::IntoResponse, routing::get, Router};
use tower_http::cors::{Any, CorsLayer};

use crate::AppState;

pub fn router(state: Arc<AppState>) -> Router {
    let rest = Router::new()
        .route("/metrics", get(metrics))
        .merge(workspaces::router())
        .merge(raw_assets::router())
        .merge(lake::router())
        .merge(datasets::router())
        .merge(dbt::router())
        .merge(environments::router())
        .merge(query_execution::router())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .layer(DefaultBodyLimit::max(
            crate::shared::storage::local_raw::MAX_UPLOAD_BYTES + 1024 * 1024,
        ))
        .with_state(state.clone());
    let app = match crate::mcp::router(state) {
        Some(mcp) => rest.merge(mcp),
        None => rest,
    };
    app.layer(axum::middleware::from_fn(
        crate::shared::observability::record_http_request,
    ))
}

async fn metrics() -> impl IntoResponse {
    crate::shared::observability::encode()
}

pub fn valid_name(value: String) -> Result<String, crate::routes::ApiError> {
    crate::modules::datasets::model::validate_name(&value).map_err(bad)
}
