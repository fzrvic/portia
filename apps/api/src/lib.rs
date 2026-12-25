use std::sync::Arc;

pub mod datasets;
pub mod dbt;
pub mod environments;
pub mod error;
pub mod job_status;
pub mod lake;
pub mod mcp;
pub mod observability;
pub mod query_execution;
pub mod raw_assets;
pub mod routes;
pub mod schema;
pub mod sql_engine;
pub mod storage;
pub mod temporal;
pub mod workflows;
pub mod workload;
pub mod workspaces;

#[cfg(test)]
mod architecture_tests;

pub struct AppState {
    pub pool: sqlx::PgPool,
    pub query_jobs: query_execution::manager::QueryJobManager,
    pub kaggle_imports: raw_assets::kaggle::service::KaggleImportManager,
    pub url_imports: raw_assets::url::service::UrlImportService,
    pub google_drive_imports: raw_assets::google_drive::service::GoogleDriveImportManager,
    pub temporal: temporal::TemporalClient,
    pub workspace_repo: Arc<dyn workspaces::WorkspaceRepository>,

    pub environment_repo: Arc<dyn environments::EnvironmentRepository>,
    pub query_execution_repo: Arc<dyn query_execution::QueryExecutionRepository>,
    pub raw_repo: Arc<dyn raw_assets::RawRepository>,
    pub lake_repo: Arc<dyn lake::LakeRepository>,
    pub dataset_repo: Arc<dyn datasets::DatasetRepository>,
    pub raw_job_repo: Arc<dyn raw_assets::RawJobRepository>,
    pub lake_job_repo: Arc<dyn lake::LakeJobRepository>,
    pub dataset_job_repo: Arc<dyn datasets::DatasetJobRepository>,
    pub google_drive_job_repo: Arc<dyn raw_assets::GoogleDriveJobRepository>,
    pub dbt_project_repo: Arc<dyn dbt::DbtProjectRepository>,
    pub dbt_project_store: Arc<dyn dbt::DbtProjectStore>,
    pub dbt_materialization_repo: Arc<dyn dbt::DbtMaterializationRepository>,
    pub lake_change_outbox_repo:
        Arc<dyn lake::repository::change_outbox::LakeChangeOutboxRepository>,
    pub workflow_dispatch_outbox_repo: Arc<dyn temporal::WorkflowDispatchOutboxRepository>,
    pub workspace_lake_refresh_repo:
        Arc<dyn datasets::materialization::WorkspaceLakeRefreshRepository>,
    pub workspace_cleaner: Arc<dyn workspaces::WorkspaceStorageCleaner>,
    pub lake_catalog_manager: Arc<dyn lake::LakeCatalogManager>,
    pub raw_storage: Arc<dyn raw_assets::RawStorageManager>,
    pub environment_schema_inspector: Arc<dyn environments::EnvironmentSchemaInspector>,
    pub environment_database_provisioner: Arc<dyn environments::EnvironmentDatabaseProvisioner>,
}
