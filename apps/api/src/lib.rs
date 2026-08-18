use std::sync::Arc;

pub mod mcp;
pub mod models;
pub mod repositories;
pub mod routes;
pub mod services;
pub mod storage;
pub mod workflows;

pub struct AppState {
    pub pool: sqlx::PgPool,
    pub jobs: services::execution::JobManager,
    pub kaggle_imports: services::kaggle::KaggleImportManager,
    pub google_drive_imports: services::google_drive::GoogleDriveImportManager,
    pub temporal: services::temporal_client::TemporalClient,
    pub workspace_repo: Arc<dyn repositories::WorkspaceRepository>,
    pub environment_repo: Arc<dyn repositories::EnvironmentRepository>,
    pub query_execution_repo: Arc<dyn repositories::QueryExecutionRepository>,
    pub raw_repo: Arc<dyn repositories::RawRepository>,
    pub lake_repo: Arc<dyn repositories::LakeRepository>,
    pub dataset_repo: Arc<dyn repositories::DatasetRepository>,
    pub raw_job_repo: Arc<dyn repositories::RawJobRepository>,
    pub lake_job_repo: Arc<dyn repositories::LakeJobRepository>,
    pub dataset_job_repo: Arc<dyn repositories::DatasetJobRepository>,
    pub google_drive_job_repo: Arc<dyn repositories::GoogleDriveJobRepository>,
}
