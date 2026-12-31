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
use tracing::{error, info, warn};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use portia_api::workflows::{
    activities::JobActivities, dataset_reconciliation::DatasetReconciliationWorkflow,
    dbt_materialization::DbtMaterializationWorkflow,
    google_drive_import::GoogleDriveImportWorkflow, kaggle_import::KaggleImportWorkflow,
    lake_ingestion::LakeIngestionWorkflow, query_execution::QueryExecutionWorkflow,
    url_import::UrlImportWorkflow, workspace_lake_refresh::WorkspaceLakeRefreshWorkflow, JOB_TASK_QUEUE,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "portia_worker=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let url_downloader = portia_api::raw_assets::url::client::UrlDownloader::from_env()
        .map_err(std::io::Error::other)?;
    let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://portia:portia_password@localhost:5432/portia_db".to_string()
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
    portia_api::storage::object_storage::ensure_bucket()
        .await
        .map_err(std::io::Error::other)?;
    let dispatcher_client = portia_api::temporal::TemporalClient::connect(
        &temporal_address,
        &temporal_namespace,
    )
    .await
    .map_err(std::io::Error::other)?;
    let workflow_routing_policy = portia_api::temporal::WorkflowRoutingPolicy::from_env()
        .map_err(|error| std::io::Error::other(format!("Invalid workflow routing config: {error}")))?;
    let workflow_router: Arc<dyn portia_api::temporal::WorkflowRouter> = Arc::new(
        portia_api::temporal::StaticWorkflowRouter::new(workflow_routing_policy),
    );
    let dispatch_poll_interval_ms = env::var("WORKFLOW_DISPATCH_POLL_INTERVAL_MS")
        .ok()
        .map(|value| {
            value.parse::<u64>().ok().filter(|ms| *ms > 0).ok_or_else(|| {
                std::io::Error::other(
                    "WORKFLOW_DISPATCH_POLL_INTERVAL_MS must be a positive integer",
                )
            })
        })
        .transpose()?
        .unwrap_or(250);
    let dispatcher = portia_api::datasets::materialization::dispatcher::LakeChangeDispatcher::new(
        Arc::new(
            portia_api::lake::repository::pg_change_outbox::PostgresLakeChangeOutboxRepository::new(pool.clone()),
        ),
        Arc::new(
            portia_api::datasets::materialization::repository::pg_refresh::PostgresWorkspaceLakeRefreshRepository::with_router(
                pool.clone(),
                workflow_router.clone(),
            ),
        ),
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
    let outbox_dispatch_service = portia_api::temporal::DurableTaskDispatchService::for_route(
        Arc::new(
            portia_api::temporal::PostgresWorkflowDispatchOutboxRepository::new(
                pool.clone(),
            ),
        ),
        Arc::new(dispatcher_client.clone()),
        portia_api::temporal::WorkflowRoute::rust(),
    );
    info!(
        dispatch_poll_interval_ms,
        orchestrator = "rust",
        task_queue = portia_api::temporal::RUST_TASK_QUEUE,
        "workflow outbox dispatcher configured"
    );
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(dispatch_poll_interval_ms));
        loop {
            interval.tick().await;
            if let Err(error) = outbox_dispatch_service.dispatch_batch(50, 60).await {
                error!(%error, "workflow outbox dispatch pass failed");
            }
        }
    });
    let retention_interval = portia_api::dbt::retention::configured_retention_interval()
        .map_err(std::io::Error::other)?;
    info!(
        retention_interval_seconds = retention_interval.as_secs(),
        "dbt retention scheduler configured"
    );
    let retention = portia_api::dbt::DbtRetentionService::new(
        Arc::new(
            portia_api::dbt::PostgresDbtMaterializationRepository::new(pool.clone()),
        ),
        Arc::new(portia_api::dbt::PostgresDbtProjectRepository::new(pool.clone())),
        portia_api::dbt::storage::configured_store(),
        Arc::new(portia_api::storage::S3ObjectStore::new()),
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
    metric_tags.insert("service".to_string(), "portia-worker".to_string());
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
            get(|| async { portia_api::observability::encode() }),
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
            .identity("portia-worker".to_string())
            .build(),
    )
    .await?;
    let client = Client::new(connection, ClientOptions::new(&temporal_namespace).build())?;
    let dataset_repo =
        Arc::new(portia_api::datasets::PostgresDatasetRepository::new(pool.clone()));
    let dataset_job_repo =
        Arc::new(portia_api::datasets::PostgresDatasetJobRepository::new(pool.clone()));
    let dbt_materialization_repo = Arc::new(
        portia_api::dbt::PostgresDbtMaterializationRepository::new(pool.clone()),
    );
    let dbt_project_repo =
        Arc::new(portia_api::dbt::PostgresDbtProjectRepository::new(pool.clone()));
    let environment_repo = Arc::new(
        portia_api::environments::PostgresEnvironmentRepository::new(pool.clone()),
    );
    let google_drive_job_repo = Arc::new(
        portia_api::raw_assets::PostgresGoogleDriveJobRepository::new(pool.clone()),
    );
    let lake_repo = Arc::new(portia_api::lake::PostgresLakeRepository::new(
        pool.clone(),
    ));
    let lake_job_repo = Arc::new(portia_api::lake::PostgresLakeJobRepository::new(
        pool.clone(),
    ));
    let lake_change_outbox_repo = Arc::new(
        portia_api::lake::repository::pg_change_outbox::PostgresLakeChangeOutboxRepository::new(pool.clone()),
    );
    let query_execution_repo = Arc::new(
        portia_api::query_execution::PostgresQueryExecutionRepository::new(pool.clone()),
    );
    {
        let repository = query_execution_repo.clone();
        let client = dispatcher_client.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                if let Err(error) =
                    portia_api::query_execution::service::reconcile_rust_query_cancellations(
                        &repository, &client,
                    )
                    .await
                {
                    warn!(%error, "Could not load pending Rust query cancellations");
                }
            }
        });
    }
    let raw_repo =
        Arc::new(portia_api::raw_assets::PostgresRawRepository::new(pool.clone()));
    let raw_job_repo =
        Arc::new(portia_api::raw_assets::PostgresRawJobRepository::new(pool.clone()));
    let workspace_lake_refresh_repo = Arc::new(
        portia_api::datasets::materialization::repository::pg_refresh::PostgresWorkspaceLakeRefreshRepository::new(pool.clone()),
    );
    let lake_catalog_manager =
        Arc::new(portia_api::lake::DuckDbLakeCatalogEngine::new());
    let lake_environment_reconciler =
        Arc::new(portia_api::sql_engine::DuckDbEnvironmentDatabaseReconciler);
    let object_store = Arc::new(portia_api::storage::S3ObjectStore::new());
    let raw_storage = Arc::new(portia_api::raw_assets::LocalAndObjectRawStorage::new());
    let workspace_lock_manager = Arc::new(
        portia_api::datasets::materialization::pg_locking::PostgresWorkspaceLockManager::new(
            pool.clone(),
        ),
    );
    let google_drive_importer = Arc::new(
        portia_api::raw_assets::google_drive::service::GoogleDriveDownloadProvider::from_env(),
    );
    let kaggle_importer =
        Arc::new(portia_api::raw_assets::kaggle::service::KaggleDownloadProvider::from_env());
    let query_engine_executor = Arc::new(portia_api::sql_engine::DuckDbSqlEngine::new());
    let telemetry_recorder =
        Arc::new(portia_api::observability::PrometheusTelemetryRecorder::new());

    let workload_limiter: Arc<dyn portia_api::workload::WorkloadLimiter> =
        Arc::new(portia_api::workload::TokioWorkloadLimiter::with_current_limits());
    let repository_workload = || {
        portia_api::workload::LimitedWorkloadService::new(
            workload_limiter.clone(),
            portia_api::workload::WorkloadClass::Repository,
        )
    };
    let workspace_lake_refresh_service =
        portia_api::datasets::DatasetMaterializationService::new(
            workspace_lake_refresh_repo,
            dataset_repo.clone(),
            lake_repo.clone(),
            environment_repo,
            lake_change_outbox_repo.clone(),
            lake_environment_reconciler,
            workspace_lock_manager,
            telemetry_recorder.clone(),
        );
    let dbt_lake_promotion_service = portia_api::dbt::DbtLakePromotionService::new(
        dbt_materialization_repo.clone(),
        dbt_project_repo.clone(),
        lake_repo.clone(),
        lake_catalog_manager.clone(),
        object_store,
        telemetry_recorder,
        Some(lake_change_outbox_repo.clone()),
    );
    let dbt_materialization_service = portia_api::dbt::DbtMaterializationService::new(
        dbt_materialization_repo,
        dbt_project_repo,
        Arc::new(dbt_lake_promotion_service),
    );
    let lake_ingestion_service =
        portia_api::lake::ingestion::LakeIngestionService::with_outbox(
            lake_job_repo,
            raw_repo.clone(),
            raw_storage.clone(),
            lake_catalog_manager,
            lake_repo.clone(),
            repository_workload(),
            lake_change_outbox_repo.clone(),
        );
    let dataset_reconciliation_service =
        portia_api::datasets::DatasetReconciliationService::with_outbox(
            dataset_job_repo,
            dataset_repo,
            lake_repo,
            repository_workload(),
            lake_change_outbox_repo.clone(),
        );
    let query_execution_runner_service =
        portia_api::query_execution::QueryExecutionRunnerService::new(
            query_execution_repo,
            query_engine_executor,
            portia_api::workload::LimitedWorkloadService::new(
                workload_limiter.clone(),
                portia_api::workload::WorkloadClass::Query,
            ),
        );
    if let Some(token) = env::var("RUST_EXECUTION_TOKEN")
        .ok()
        .filter(|value| !value.is_empty())
    {
        if !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(std::io::Error::other("Invalid RUST_EXECUTION_TOKEN").into());
        }
        let address: SocketAddr = env::var("RUST_EXECUTION_ADDRESS")
            .unwrap_or_else(|_| "127.0.0.1:4001".into())
            .parse()?;
        let listener = tokio::net::TcpListener::bind(address).await?;
        let service = portia_api::query_execution::operation::QueryOperationService::new(
            pool.clone(),
            query_execution_runner_service.clone(),
        );
        let router = portia_api::routes::query_operation::router(service, token);
        tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, router).await {
                error!(%error, "private query execution server stopped");
            }
        });
        info!(%address, "private query execution listening");
    }
    let kaggle_raw_import_service =
        portia_api::raw_assets::kaggle::runner::KaggleRawImportService::new(
            raw_job_repo,
            raw_repo.clone(),
            raw_storage.clone(),
            kaggle_importer,
            portia_api::workload::LimitedWorkloadService::new(
                workload_limiter.clone(),
                portia_api::workload::WorkloadClass::ExternalRawImport,
            ),
        );
    let google_drive_raw_import_service =
        portia_api::raw_assets::google_drive::runner::GoogleDriveRawImportService::new(
            google_drive_job_repo,
            raw_repo,
            raw_storage.clone(),
            google_drive_importer,
            portia_api::workload::LimitedWorkloadService::new(
                workload_limiter.clone(),
                portia_api::workload::WorkloadClass::ExternalRawImport,
            ),
        );

    let url_import_runner = portia_api::raw_assets::url::runner::UrlImportRunner::new(
        Arc::new(portia_api::raw_assets::repository::PostgresUrlJobRepository::new(pool.clone())),
        raw_storage,
        portia_api::workload::LimitedWorkloadService::new(
            workload_limiter, portia_api::workload::WorkloadClass::ExternalRawImport,
        ),
    )
    .with_downloader(Arc::new(url_downloader));
    let url_maintenance = url_import_runner.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            if let Err(error) = url_maintenance.maintain(&dispatcher_client).await {
                tracing::warn!(%error, "URL import maintenance failed");
            }
        }
    });
    let activities = JobActivities::new(
        url_import_runner,
        workspace_lake_refresh_service,
        dbt_materialization_service,
        lake_ingestion_service,
        dataset_reconciliation_service,
        kaggle_raw_import_service,
        google_drive_raw_import_service,
        query_execution_runner_service,
    );

    let options = WorkerOptions::new(JOB_TASK_QUEUE)
        .register_workflow::<KaggleImportWorkflow>()?
        .register_workflow::<GoogleDriveImportWorkflow>()?
        .register_workflow::<UrlImportWorkflow>()?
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
