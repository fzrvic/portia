mod datasets;
mod environments;
mod executions;
mod workspaces;

use std::sync::Arc;

use axum::{
    routing::{get, post},
    Router,
};
use tower_http::cors::{Any, CorsLayer};

use crate::AppState;

pub type ApiError = (axum::http::StatusCode, String);
pub type ApiResult<T> = Result<T, ApiError>;

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/auth/me", get(workspaces::get_me))
        .route(
            "/api/datasets/:dataset_id/download",
            get(datasets::download),
        )
        .route(
            "/api/workspaces",
            get(workspaces::list).post(workspaces::create),
        )
        .route("/api/workspaces/:id", get(workspaces::details))
        .route(
            "/api/workspaces/:id/datasets",
            get(datasets::list).post(datasets::create),
        )
        .route(
            "/api/workspaces/:id/environments",
            get(environments::list).post(environments::create),
        )
        .route(
            "/api/workspaces/:id/environments/:env_id/schema",
            get(environments::schema),
        )
        .route(
            "/api/workspaces/:id/environments/:env_id/load-dataset",
            post(environments::load_dataset),
        )
        .route(
            "/api/workspaces/:id/environments/:env_id/query",
            post(environments::query),
        )
        .route("/api/workspaces/:id/executions", get(executions::list))
        .route(
            "/api/workspaces/:id/executions/events",
            get(executions::events),
        )
        .route(
            "/api/workspaces/:id/executions/:job_id",
            get(executions::get),
        )
        .route(
            "/api/workspaces/:id/executions/:job_id/result",
            get(executions::result),
        )
        .route(
            "/api/workspaces/:id/executions/:job_id/cancel",
            post(executions::cancel),
        )
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .with_state(state)
}
