use std::{collections::HashMap, env, net::SocketAddr, str::FromStr, sync::Arc, time::Duration};

use axum::{routing::get, Router};
use sqlx::postgres::PgPoolOptions;
use temporalio_client::{Client, ClientOptions, Connection, ConnectionOptions};
use temporalio_common::telemetry::{
    metrics::CoreMeter, start_prometheus_metric_exporter, PrometheusExporterOptions,
    TelemetryOptions,
};
use temporalio_sdk::{Worker, WorkerOptions};
use temporalio_sdk_core::{CoreRuntime, RuntimeOptions, Url};
use tracing::{error, info};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use learnsql_api::workflows::{
    activities::JobActivities, dataset_reconciliation::DatasetReconciliationWorkflow,
    dbt_materialization::DbtMaterializationWorkflow,
    google_drive_import::GoogleDriveImportWorkflow, kaggle_import::KaggleImportWorkflow,
    lake_ingestion::LakeIngestionWorkflow, query_execution::QueryExecutionWorkflow,
    workspace_lake_refresh::WorkspaceLakeRefreshWorkflow, JOB_TASK_QUEUE,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "learnsql_worker=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://learnsql:learnsql_password@localhost:5432/learnsql_db".to_string()
    });
    let temporal_address = env::var("TEMPORAL_ADDRESS")
        .or_else(|_| env::var("TEMPORAL_URL"))
        .unwrap_or_else(|_| "http://localhost:7233".to_string());
    let temporal_namespace =
        env::var("TEMPORAL_NAMESPACE").unwrap_or_else(|_| "default".to_string());
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await?;
    learnsql_api::infrastructure::storage::object_storage::ensure_bucket()
        .await
        .map_err(std::io::Error::other)?;
    let dispatcher_client =
        learnsql_api::infrastructure::temporal::client::TemporalClient::connect(
            &temporal_address,
            &temporal_namespace,
        )
        .await
        .map_err(std::io::Error::other)?;
    let dispatcher = learnsql_api::application::lake_change_dispatcher::LakeChangeDispatcher::new(
        Arc::new(
            learnsql_api::infrastructure::postgres::PostgresLakeChangeOutboxRepository::new(
                pool.clone(),
            ),
        ),
        Arc::new(
            learnsql_api::infrastructure::postgres::PostgresWorkspaceLakeRefreshRepository::new(
                pool.clone(),
            ),
        ),
        Arc::new(dispatcher_client),
    );
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        loop {
            interval.tick().await;
            if let Err(error) = dispatcher.dispatch_pending().await {
                error!(%error, "lake change dispatch pass failed");
            }
        }
    });
    let retention_interval =
        learnsql_api::application::dbt_retention::configured_retention_interval()
            .map_err(std::io::Error::other)?;
    info!(
        retention_interval_seconds = retention_interval.as_secs(),
        "dbt retention scheduler configured"
    );
    let retention = learnsql_api::application::dbt_retention::DbtRetentionService::new(
        Arc::new(
            learnsql_api::infrastructure::postgres::PostgresDbtMaterializationRepository::new(
                pool.clone(),
            ),
        ),
        Arc::new(
            learnsql_api::infrastructure::postgres::PostgresDbtProjectRepository::new(pool.clone()),
        ),
        learnsql_api::infrastructure::storage::dbt_project_store::configured_store(),
        Arc::new(learnsql_api::infrastructure::storage::object_storage::S3ObjectStore::new()),
    );
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(retention_interval);
        loop {
            interval.tick().await;
            if let Err(error) = retention.purge_expired(chrono::Utc::now()).await {
                error!(%error, "dbt retention cleanup pass failed");
            }
        }
    });

    let metrics_address: SocketAddr = env::var("PROMETHEUS_METRICS_ADDRESS")
        .unwrap_or_else(|_| "0.0.0.0:9090".to_string())
        .parse()
        .map_err(|error| {
            std::io::Error::other(format!("invalid PROMETHEUS_METRICS_ADDRESS: {error}"))
        })?;
    let mut metric_tags = HashMap::new();
    metric_tags.insert("service".to_string(), "learnsql-worker".to_string());
    let prometheus = start_prometheus_metric_exporter(
        PrometheusExporterOptions::builder()
            .socket_addr(metrics_address)
            .global_tags(metric_tags)
            .use_seconds_for_durations(true)
            .build(),
    )?;
    info!(%metrics_address, "Temporal SDK Prometheus metrics enabled");
    let application_metrics_address: SocketAddr =
        env::var("PROMETHEUS_APPLICATION_METRICS_ADDRESS")
            .unwrap_or_else(|_| "0.0.0.0:9091".to_string())
            .parse()
            .map_err(|error| {
                std::io::Error::other(format!(
                    "invalid PROMETHEUS_APPLICATION_METRICS_ADDRESS: {error}"
                ))
            })?;
    let application_metrics_listener =
        tokio::net::TcpListener::bind(application_metrics_address).await?;
    tokio::spawn(async move {
        let app = Router::new().route(
            "/metrics",
            get(|| async { learnsql_api::infrastructure::observability::encode() }),
        );
        if let Err(error) = axum::serve(application_metrics_listener, app).await {
            error!(%error, "application Prometheus metrics server stopped");
        }
    });
    info!(%application_metrics_address, "application Prometheus metrics enabled");
    let runtime = CoreRuntime::new_assume_tokio(
        RuntimeOptions::builder()
            .telemetry_options(
                TelemetryOptions::builder()
                    .metrics(prometheus.meter as Arc<dyn CoreMeter>)
                    .build(),
            )
            .build()?,
    )?;
    let connection = Connection::connect(
        ConnectionOptions::new(Url::from_str(&temporal_address)?)
            .identity("learnsql-worker".to_string())
            .build(),
    )
    .await?;
    let client = Client::new(connection, ClientOptions::new(&temporal_namespace).build())?;
    let dataset_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresDatasetRepository::new(pool.clone()),
    );
    let dataset_job_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresDatasetJobRepository::new(pool.clone()),
    );
    let dbt_materialization_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresDbtMaterializationRepository::new(
            pool.clone(),
        ),
    );
    let dbt_project_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresDbtProjectRepository::new(pool.clone()),
    );
    let environment_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresEnvironmentRepository::new(pool.clone()),
    );
    let google_drive_job_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresGoogleDriveJobRepository::new(pool.clone()),
    );
    let lake_repo =
        Arc::new(learnsql_api::infrastructure::postgres::PostgresLakeRepository::new(pool.clone()));
    let lake_job_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresLakeJobRepository::new(pool.clone()),
    );
    let lake_change_outbox_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresLakeChangeOutboxRepository::new(
            pool.clone(),
        ),
    );
    let query_execution_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresQueryExecutionRepository::new(pool.clone()),
    );
    let raw_repo =
        Arc::new(learnsql_api::infrastructure::postgres::PostgresRawRepository::new(pool.clone()));
    let raw_job_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresRawJobRepository::new(pool.clone()),
    );
    let workspace_lake_refresh_repo = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresWorkspaceLakeRefreshRepository::new(
            pool.clone(),
        ),
    );
    let lake_catalog_manager =
        Arc::new(learnsql_api::infrastructure::duckdb::lake_engine::DuckDbLakeCatalogEngine::new());
    let lake_environment_reconciler =
        Arc::new(learnsql_api::infrastructure::duckdb::DuckDbEnvironmentDatabaseReconciler);
    let object_store =
        Arc::new(learnsql_api::infrastructure::storage::object_storage::S3ObjectStore::new());
    let raw_storage = Arc::new(
        learnsql_api::infrastructure::storage::raw_manager::LocalAndObjectRawStorage::new(),
    );
    let workspace_lock_manager = Arc::new(
        learnsql_api::infrastructure::postgres::PostgresWorkspaceLockManager::new(pool.clone()),
    );
    let google_drive_importer = Arc::new(
        learnsql_api::infrastructure::imports::google_drive::PostgresGoogleDriveImporter::new(
            pool.clone(),
        ),
    );
    let kaggle_importer = Arc::new(
        learnsql_api::infrastructure::imports::kaggle::PostgresKaggleImporter::new(pool.clone()),
    );
    let query_engine_executor =
        Arc::new(learnsql_api::infrastructure::duckdb::sql_engine::DuckDbSqlEngine::new());
    let telemetry_recorder =
        Arc::new(learnsql_api::infrastructure::observability::PrometheusTelemetryRecorder::new());

    let activities = JobActivities::new(
        dataset_repo,
        dataset_job_repo,
        dbt_materialization_repo,
        dbt_project_repo,
        environment_repo,
        google_drive_job_repo,
        lake_repo,
        lake_job_repo,
        lake_change_outbox_repo,
        query_execution_repo,
        raw_repo,
        raw_job_repo,
        workspace_lake_refresh_repo,
        lake_catalog_manager,
        lake_environment_reconciler,
        object_store,
        raw_storage,
        workspace_lock_manager,
        google_drive_importer,
        kaggle_importer,
        query_engine_executor,
        telemetry_recorder,
    );

    let options = WorkerOptions::new(JOB_TASK_QUEUE)
        .register_workflow::<KaggleImportWorkflow>()?
        .register_workflow::<GoogleDriveImportWorkflow>()?
        .register_workflow::<LakeIngestionWorkflow>()?
        .register_workflow::<DatasetReconciliationWorkflow>()?
        .register_workflow::<DbtMaterializationWorkflow>()?
        .register_workflow::<WorkspaceLakeRefreshWorkflow>()?
        .register_workflow::<QueryExecutionWorkflow>()?
        .register_activities(activities)
        .build();

    let mut worker = Worker::new(&runtime, client, options)?;
    info!(task_queue = JOB_TASK_QUEUE, %temporal_address, %temporal_namespace, "Temporal worker started");
    worker.run().await?;
    Ok(())
}
