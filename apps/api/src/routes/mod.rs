mod error;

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
        .merge(crate::modules::workspaces::router())
        .merge(crate::modules::raw_assets::router())
        .merge(crate::modules::lake::router())
        .merge(crate::modules::datasets::router())
        .merge(crate::modules::dbt::router())
        .merge(crate::modules::environments::router())
        .merge(crate::modules::query_execution::router())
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
