mod datasets;
mod environments;
mod executions;
mod repository;
mod workspaces;

use std::sync::Arc;

use axum::{
    extract::DefaultBodyLimit,
    routing::{get, patch, post},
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
        .route(
            "/api/workspaces/:id",
            get(workspaces::details).delete(workspaces::delete),
        )
        .route(
            "/api/workspaces/:id/datasets",
            get(datasets::list).post(datasets::create),
        )
        .route(
            "/api/workspaces/:id/datasets/import",
            post(datasets::import),
        )
        .route(
            "/api/workspaces/:id/datasets/upload",
            post(datasets::upload),
        )
        .route(
            "/api/workspaces/:id/datasets/kaggle/search",
            get(datasets::search_kaggle),
        )
        .route(
            "/api/workspaces/:id/datasets/kaggle/import-jobs",
            post(datasets::create_kaggle_import),
        )
        .route(
            "/api/workspaces/:id/datasets/kaggle/import-jobs/:job_id",
            get(datasets::get_kaggle_import),
        )
        .route(
            "/api/workspaces/:id/datasets/:dataset_id",
            patch(datasets::update).delete(datasets::delete),
        )
        .route(
            "/api/workspaces/:id/datasets/:dataset_id/load-into/:environment_id",
            post(datasets::load_into_environment),
        )
        .route(
            "/api/workspaces/:id/repository/raw",
            get(repository::list_raw).post(repository::upload_raw),
        )
        .route(
            "/api/workspaces/:id/repository/raw/:asset_id",
            axum::routing::delete(repository::delete_raw),
        )
        .route(
            "/api/workspaces/:id/repository/raw/:asset_id/files",
            get(repository::raw_files),
        )
        .route(
            "/api/workspaces/:id/repository/lake/tables",
            get(repository::list_lake),
        )
        .route(
            "/api/workspaces/:id/repository/lake/imports",
            post(repository::import_lake),
        )
        .route(
            "/api/workspaces/:id/repository/lake/imports/:job_id",
            get(repository::get_lake_import),
        )
        .route(
            "/api/workspaces/:id/repository/lake/tables/:table_id",
            axum::routing::delete(repository::delete_lake),
        )
        .route(
            "/api/workspaces/:id/repository/warehouse/datasets",
            get(repository::list_warehouse_datasets).post(repository::create_warehouse_dataset),
        )
        .route(
            "/api/workspaces/:id/repository/warehouse/datasets/:dataset_id",
            axum::routing::delete(repository::delete_warehouse_dataset),
        )
        .route(
            "/api/workspaces/:id/environments/:env_id/warehouse-datasets/:dataset_id/load",
            post(repository::load_warehouse_dataset),
        )
        .route(
            "/api/workspaces/:id/environments/:env_id/warehouse-load-jobs/:job_id",
            get(repository::get_warehouse_load_job),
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
        .layer(DefaultBodyLimit::max(
            crate::services::dataset_repository::MAX_UPLOAD_BYTES + 1024 * 1024,
        ))
        .with_state(state)
}
