use std::sync::Arc;

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod mcp;
pub mod modules;
pub mod routes;
pub mod shared;
pub mod workflows;

#[cfg(test)]
mod architecture_tests;

pub struct AppState {
    pub pool: sqlx::PgPool,
    pub jobs: infrastructure::postgres::execution::JobManager,
    pub kaggle_imports: infrastructure::imports::kaggle::KaggleImportManager,
    pub google_drive_imports: infrastructure::imports::google_drive::GoogleDriveImportManager,
    pub temporal: infrastructure::temporal::client::TemporalClient,
    pub workspace_repo: Arc<dyn application::ports::workspace::WorkspaceRepository>,

    pub environment_repo: Arc<dyn application::ports::environment::EnvironmentRepository>,
    pub query_execution_repo:
        Arc<dyn application::ports::query_execution::QueryExecutionRepository>,
    pub raw_repo: Arc<dyn application::ports::raw::RawRepository>,
    pub lake_repo: Arc<dyn application::ports::lake::LakeRepository>,
    pub dataset_repo: Arc<dyn application::ports::dataset::DatasetRepository>,
    pub raw_job_repo: Arc<dyn application::ports::raw_job::RawJobRepository>,
    pub lake_job_repo: Arc<dyn application::ports::lake::LakeJobRepository>,
    pub dataset_job_repo: Arc<dyn application::ports::dataset::DatasetJobRepository>,
    pub google_drive_job_repo:
        Arc<dyn application::ports::google_drive_job::GoogleDriveJobRepository>,
    pub dbt_project_repo: Arc<dyn application::ports::dbt::DbtProjectRepository>,
    pub dbt_project_store: Arc<dyn application::ports::dbt_project_store::DbtProjectStore>,
    pub dbt_materialization_repo: Arc<dyn application::ports::dbt::DbtMaterializationRepository>,
    pub lake_change_outbox_repo:
        Arc<dyn application::ports::lake_change_outbox::LakeChangeOutboxRepository>,
    pub workflow_dispatch_outbox_repo:
        Arc<dyn application::ports::task_dispatch::WorkflowDispatchOutboxRepository>,
    pub workspace_lake_refresh_repo:
        Arc<dyn application::ports::workspace_lake_refresh::WorkspaceLakeRefreshRepository>,
    pub workspace_cleaner: Arc<dyn application::ports::workspace::WorkspaceStorageCleaner>,
    pub lake_catalog_manager: Arc<dyn application::ports::lake::LakeCatalogManager>,
    pub raw_storage: Arc<dyn application::ports::raw::RawStorageManager>,
    pub environment_schema_inspector:
        Arc<dyn application::ports::environment::EnvironmentSchemaInspector>,
    pub environment_database_provisioner:
        Arc<dyn application::ports::environment::EnvironmentDatabaseProvisioner>,
}
