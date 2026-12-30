use std::{env, sync::Arc};

use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use portia_api::{
    datasets, dbt, environments, lake, query_execution,
    query_execution::manager::QueryJobManager,
    raw_assets,
    raw_assets::{
        google_drive::service::GoogleDriveImportManager, kaggle::service::KaggleImportManager,
    },
    routes, sql_engine,
    sql_engine::{DuckDbEnvironmentDatabaseProvisioner, DuckDbEnvironmentSchemaInspector},
    storage,
    storage::workspace_cleaner::LocalAndObjectWorkspaceCleaner,
    temporal,
    temporal::TemporalClient,
    workspaces, AppState,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "portia_api=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://portia:portia_password@localhost:5432/portia_db".to_string()
    });
    println!("⚡ Connecting to PostgreSQL database ...");
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await
        .map_err(|error| {
            eprintln!("⚠️ Could not connect to PostgreSQL: {error}");
            error
        })?;

    println!("📦 Running PostgreSQL migrations...");
    sqlx::migrate!("./migrations").run(&pool).await?;
    storage::object_storage::ensure_bucket()
        .await
        .map_err(std::io::Error::other)?;
    sql_engine::reconciliation::remove_legacy_warehouse_files()?;
    let workflow_routing_policy = temporal::WorkflowRoutingPolicy::from_env()
        .map_err(|error| std::io::Error::other(format!("Invalid workflow routing config: {error}")))?;
    let workflow_router: Arc<dyn temporal::WorkflowRouter> =
        Arc::new(temporal::StaticWorkflowRouter::new(workflow_routing_policy));

    let workspace_repo = Arc::new(workspaces::PostgresWorkspaceRepository::new(pool.clone()));
    let environment_repo = Arc::new(environments::PostgresEnvironmentRepository::new(
        pool.clone(),
    ));
    let query_execution_repo = Arc::new(
        query_execution::PostgresQueryExecutionRepository::with_router(
            pool.clone(),
            workflow_router.clone(),
        ),
    );
    let raw_repo = Arc::new(raw_assets::PostgresRawRepository::new(pool.clone()));
    let lake_repo = Arc::new(lake::PostgresLakeRepository::new(pool.clone()));
    let dataset_repo = Arc::new(datasets::PostgresDatasetRepository::new(pool.clone()));
    let raw_job_repo = Arc::new(raw_assets::PostgresRawJobRepository::with_router(
        pool.clone(),
        workflow_router.clone(),
    ));
    let lake_job_repo = Arc::new(lake::PostgresLakeJobRepository::with_router(
        pool.clone(),
        workflow_router.clone(),
    ));
    let dataset_job_repo = Arc::new(datasets::PostgresDatasetJobRepository::with_router(
        pool.clone(),
        workflow_router.clone(),
    ));
    let google_drive_job_repo = Arc::new(
        raw_assets::PostgresGoogleDriveJobRepository::with_router(
            pool.clone(),
            workflow_router.clone(),
        ),
    );
    let dbt_project_repo = Arc::new(dbt::PostgresDbtProjectRepository::new(pool.clone()));
    let dbt_project_store = dbt::storage::configured_store();
    let dbt_materialization_repo = Arc::new(
        dbt::PostgresDbtMaterializationRepository::with_router(
            pool.clone(),
            workflow_router.clone(),
        ),
    );
    let lake_change_outbox_repo = Arc::new(
        lake::repository::pg_change_outbox::PostgresLakeChangeOutboxRepository::new(pool.clone()),
    );
    let workflow_dispatch_outbox_repo = Arc::new(
        temporal::PostgresWorkflowDispatchOutboxRepository::new(pool.clone()),
    );
    let workspace_lake_refresh_repo = Arc::new(
        datasets::materialization::repository::pg_refresh::PostgresWorkspaceLakeRefreshRepository::with_router(
            pool.clone(),
            workflow_router.clone(),
        ),
    );
    let workspace_cleaner = Arc::new(LocalAndObjectWorkspaceCleaner::new());
    let lake_catalog_manager = Arc::new(lake::DuckDbLakeCatalogEngine::new());
    let raw_storage = Arc::new(raw_assets::LocalAndObjectRawStorage::new());
    let environment_schema_inspector = Arc::new(DuckDbEnvironmentSchemaInspector::new());
    let environment_database_provisioner = Arc::new(DuckDbEnvironmentDatabaseProvisioner);
    let environment_provisioning = environments::EnvironmentProvisioningService::new(
        environment_repo.clone(),
        environment_database_provisioner.clone(),
    );

    let workspace_service = workspaces::WorkspaceApplicationService::with_dependencies(
        workspace_repo.clone(),
        workspace_cleaner.clone(),
        environment_repo.clone(),
        environment_database_provisioner.clone(),
    );

    workspace_service.seed_default_data().await?;
    let workspace_ids: Vec<uuid::Uuid> = workspace_service
        .list_workspaces()
        .await?
        .into_iter()
        .map(|w| w.id)
        .collect();
    let removed = environment_provisioning
        .reconcile_legacy_environments(&workspace_ids)
        .await?;
    environment_provisioning
        .provision_stable_databases()
        .await?;
    if removed > 0 {
        println!("♻️ Replaced {removed} legacy browser-local environment(s)");
    }

    let jobs = QueryJobManager::new(pool.clone());
    let recovered = jobs.recover().await?;
    if recovered > 0 {
        println!("♻️ Requeued {recovered} interrupted query job(s)");
    }
    let kaggle_imports = KaggleImportManager::new(raw_job_repo.clone(), raw_repo.clone());
    let interrupted_imports = kaggle_imports.recover().await?;
    if interrupted_imports > 0 {
        println!("♻️ Marked {interrupted_imports} interrupted Kaggle import(s) as failed");
    }
    if kaggle_imports.configured() {
        println!("📚 Kaggle dataset import is configured");
    } else {
        println!("ℹ️ Kaggle dataset import is disabled; set KAGGLE_API_TOKEN to enable it");
    }

    let google_drive_imports =
        GoogleDriveImportManager::new(google_drive_job_repo.clone(), raw_repo.clone());
    if google_drive_imports.configured() {
        println!("📚 Google Drive import is configured");
    } else {
        println!("ℹ️ Google Drive import is disabled; set GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, and GOOGLE_REFRESH_TOKEN to enable it");
    }

    let temporal_url = env::var("TEMPORAL_ADDRESS")
        .or_else(|_| env::var("TEMPORAL_URL"))
        .unwrap_or_else(|_| "http://localhost:7233".to_string());
    let temporal_namespace =
        env::var("TEMPORAL_NAMESPACE").unwrap_or_else(|_| "default".to_string());
    let temporal = TemporalClient::connect(&temporal_url, &temporal_namespace)
        .await
        .map_err(|error| std::io::Error::other(format!("Temporal connection failed: {error}")))?;
    println!("🌀 Connected to Temporal.io workflow engine at {temporal_url} in namespace {temporal_namespace}");

    let url_max_bytes = env::var("URL_IMPORT_MAX_BYTES")
        .ok()
        .map(|value| value.parse::<i64>().ok().filter(|bytes| *bytes > 0)
            .ok_or_else(|| std::io::Error::other("URL_IMPORT_MAX_BYTES must be a positive integer")))
        .transpose()?
        .unwrap_or(portia_api::raw_assets::url::model::DEFAULT_MAX_BYTES);
    let url_imports = portia_api::raw_assets::url::service::UrlImportService::new(
        Arc::new(portia_api::raw_assets::repository::PostgresUrlJobRepository::with_router(
            pool.clone(),
            workflow_router,
        )),
        env::var("URL_IMPORT_ENABLED").is_ok_and(|value| value.eq_ignore_ascii_case("true")),
    ).with_max_bytes(url_max_bytes);

    let app = routes::router(Arc::new(AppState {
        pool,
        query_jobs: jobs,
        kaggle_imports,
        url_imports,
        google_drive_imports,
        temporal,
        workspace_repo,
        environment_repo,
        query_execution_repo,
        raw_repo,
        lake_repo,
        dataset_repo,
        raw_job_repo,
        lake_job_repo,
        dataset_job_repo,
        google_drive_job_repo,
        dbt_project_repo,
        dbt_project_store,
        dbt_materialization_repo,
        lake_change_outbox_repo,
        workflow_dispatch_outbox_repo,
        workspace_lake_refresh_repo,
        workspace_cleaner,
        lake_catalog_manager,
        raw_storage,
        environment_schema_inspector,
        environment_database_provisioner,
    }));

    let address = "0.0.0.0:4000";
    println!("🚀 Portia Rust Backend running live at http://{address}");
    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
