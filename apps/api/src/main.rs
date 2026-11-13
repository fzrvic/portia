use std::{env, sync::Arc};

use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use learnsql_api::{
    infrastructure::{
        self, imports::kaggle::KaggleImportManager, postgres::execution::JobManager,
        temporal::client::TemporalClient,
    },
    routes, AppState,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "learnsql_api=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://learnsql:learnsql_password@localhost:5432/learnsql_db".to_string()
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
    infrastructure::storage::object_storage::ensure_bucket()
        .await
        .map_err(std::io::Error::other)?;
    infrastructure::duckdb::reconciliation::remove_legacy_warehouse_files()?;
    let workspace_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresWorkspaceRepository::new(pool.clone()),
    );
    let environment_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresEnvironmentRepository::new(pool.clone()),
    );
    let query_execution_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresQueryExecutionRepository::new(pool.clone()),
    );
    let raw_repo =
        Arc::new(learnsql_api::infrastructure::postgres::PostgresRawRepository::new(pool.clone()));
    let lake_repo =
        Arc::new(learnsql_api::infrastructure::postgres::PostgresLakeRepository::new(pool.clone()));
    let dataset_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresDatasetRepository::new(pool.clone()),
    );
    let raw_job_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresRawJobRepository::new(pool.clone()),
    );
    let lake_job_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresLakeJobRepository::new(pool.clone()),
    );
    let dataset_job_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresDatasetJobRepository::new(pool.clone()),
    );
    let google_drive_job_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresGoogleDriveJobRepository::new(pool.clone()),
    );
    let dbt_project_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresDbtProjectRepository::new(pool.clone()),
    );
    let dbt_project_store =
        learnsql_api::infrastructure::storage::dbt_project_store::configured_store();
    let dbt_materialization_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresDbtMaterializationRepository::new(
            pool.clone(),
        ),
    );
    let lake_change_outbox_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresLakeChangeOutboxRepository::new(
            pool.clone(),
        ),
    );
    let workflow_dispatch_outbox_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresWorkflowDispatchOutboxRepository::new(
            pool.clone(),
        ),
    );
    let workspace_lake_refresh_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresWorkspaceLakeRefreshRepository::new(
            pool.clone(),
        ),
    );
    let workspace_cleaner = Arc::new(
        learnsql_api::infrastructure::storage::workspace_cleaner::LocalAndObjectWorkspaceCleaner::new(),
    );
    let lake_catalog_manager =
        Arc::new(learnsql_api::infrastructure::duckdb::lake_engine::DuckDbLakeCatalogEngine::new());
    let raw_storage = Arc::new(
        learnsql_api::infrastructure::storage::raw_manager::LocalAndObjectRawStorage::new(),
    );
    let environment_schema_inspector = Arc::new(
        learnsql_api::infrastructure::duckdb::sql_engine::DuckDbEnvironmentSchemaInspector::new(),
    );
    let environment_database_provisioner =
        Arc::new(learnsql_api::infrastructure::duckdb::DuckDbEnvironmentDatabaseProvisioner);
    let environment_provisioning =
        learnsql_api::modules::environments::EnvironmentProvisioningService::new(
            environment_repo.clone(),
            environment_database_provisioner.clone(),
        );

    let workspace_service =
        learnsql_api::application::WorkspaceApplicationService::with_dependencies(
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

    let jobs = JobManager::new(pool.clone());
    let recovered = jobs.recover().await?;
    if recovered > 0 {
        println!("♻️ Requeued {recovered} interrupted query job(s)");
    }
    let kaggle_imports = KaggleImportManager::new(pool.clone(), raw_repo.clone())
        .with_workflow_outbox(workflow_dispatch_outbox_repo.clone());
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
        learnsql_api::infrastructure::imports::google_drive::GoogleDriveImportManager::new(
            pool.clone(),
            raw_repo.clone(),
        )
        .with_workflow_outbox(workflow_dispatch_outbox_repo.clone());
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

    let app = routes::router(Arc::new(AppState {
        pool,
        jobs,
        kaggle_imports,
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
    println!("🚀 LearnSQL Rust Backend running live at http://{address}");
    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
