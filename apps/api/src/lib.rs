use std::sync::Arc;

pub mod models;
pub mod routes;
pub mod services;
pub mod storage;
pub mod workflows;

pub struct AppState {
    pub pool: sqlx::PgPool,
    pub jobs: services::execution::JobManager,
    pub kaggle_imports: services::kaggle::KaggleImportManager,
    pub temporal: services::temporal_client::TemporalClient,
    pub workspace_repo: Arc<dyn services::workspace::WorkspaceRepository>,
    pub dataset_repo: Arc<dyn services::dataset::DatasetRepository>,
}
