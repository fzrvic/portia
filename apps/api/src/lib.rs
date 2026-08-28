use std::sync::Arc;

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod mcp;
pub mod models;
pub mod repositories;
pub mod routes;
pub mod storage;
pub mod workflows;

pub struct AppState {
    pub pool: sqlx::PgPool,
    pub jobs: infrastructure::postgres::execution::JobManager,
    pub kaggle_imports: infrastructure::imports::kaggle::KaggleImportManager,
    pub google_drive_imports: infrastructure::imports::google_drive::GoogleDriveImportManager,
    pub temporal: infrastructure::temporal::client::TemporalClient,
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
    pub dbt_project_repo: Arc<dyn application::ports::dbt::DbtProjectRepository>,
    pub dbt_project_store: Arc<dyn application::ports::dbt_project_store::DbtProjectStore>,
    pub dbt_materialization_repo: Arc<dyn application::ports::dbt::DbtMaterializationRepository>,
    pub lake_change_outbox_repo: Arc<dyn repositories::LakeChangeOutboxRepository>,
}
