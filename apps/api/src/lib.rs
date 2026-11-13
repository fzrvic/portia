use std::sync::Arc;

pub mod mcp;
pub mod modules;
pub mod routes;
pub mod shared;
pub mod workflows;

#[cfg(test)]
mod architecture_tests;

pub struct AppState {
    pub pool: sqlx::PgPool,
    pub query_jobs: modules::query_execution::manager::QueryJobManager,
    pub kaggle_imports: modules::raw_assets::kaggle::service::KaggleImportManager,
    pub google_drive_imports: modules::raw_assets::google_drive::service::GoogleDriveImportManager,
    pub temporal: shared::temporal::TemporalClient,
    pub workspace_repo: Arc<dyn modules::workspaces::WorkspaceRepository>,

    pub environment_repo: Arc<dyn modules::environments::EnvironmentRepository>,
    pub query_execution_repo: Arc<dyn modules::query_execution::QueryExecutionRepository>,
    pub raw_repo: Arc<dyn modules::raw_assets::RawRepository>,
    pub lake_repo: Arc<dyn modules::lake::LakeRepository>,
    pub dataset_repo: Arc<dyn modules::datasets::DatasetRepository>,
    pub raw_job_repo: Arc<dyn modules::raw_assets::RawJobRepository>,
    pub lake_job_repo: Arc<dyn modules::lake::LakeJobRepository>,
    pub dataset_job_repo: Arc<dyn modules::datasets::DatasetJobRepository>,
    pub google_drive_job_repo: Arc<dyn modules::raw_assets::GoogleDriveJobRepository>,
    pub dbt_project_repo: Arc<dyn modules::dbt::DbtProjectRepository>,
    pub dbt_project_store: Arc<dyn modules::dbt::DbtProjectStore>,
    pub dbt_materialization_repo: Arc<dyn modules::dbt::DbtMaterializationRepository>,
    pub lake_change_outbox_repo:
        Arc<dyn modules::lake::repository::change_outbox::LakeChangeOutboxRepository>,
    pub workflow_dispatch_outbox_repo: Arc<dyn shared::temporal::WorkflowDispatchOutboxRepository>,
    pub workspace_lake_refresh_repo: Arc<dyn modules::lake_refresh::WorkspaceLakeRefreshRepository>,
    pub workspace_cleaner: Arc<dyn modules::workspaces::WorkspaceStorageCleaner>,
    pub lake_catalog_manager: Arc<dyn modules::lake::LakeCatalogManager>,
    pub raw_storage: Arc<dyn modules::raw_assets::RawStorageManager>,
    pub environment_schema_inspector: Arc<dyn modules::environments::EnvironmentSchemaInspector>,
    pub environment_database_provisioner:
        Arc<dyn modules::environments::EnvironmentDatabaseProvisioner>,
}
