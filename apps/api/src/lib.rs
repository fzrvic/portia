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
    pub environment_repo: Arc<dyn services::environment::EnvironmentRepository>,
    pub query_execution_repo: Arc<dyn services::execution::QueryExecutionRepository>,
    pub raw_repo: Arc<dyn services::repository::RawRepository>,
    pub lake_repo: Arc<dyn services::repository::LakeRepository>,
    pub repository_dataset_repo: Arc<dyn services::repository::RepositoryDatasetRepository>,
    pub raw_job_repo: Arc<dyn services::job::RawJobRepository>,
    pub lake_job_repo: Arc<dyn services::job::LakeJobRepository>,
    pub dataset_job_repo: Arc<dyn services::job::DatasetJobRepository>,
}
