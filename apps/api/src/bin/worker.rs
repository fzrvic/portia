use std::{env, str::FromStr};

use sqlx::postgres::PgPoolOptions;
use temporalio_client::{Client, ClientOptions, Connection, ConnectionOptions};
use temporalio_common::telemetry::TelemetryOptions;
use temporalio_sdk::{Worker, WorkerOptions};
use temporalio_sdk_core::{CoreRuntime, RuntimeOptions, Url};
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use learnsql_api::workflows::{
    activities::JobActivities, dataset_reconciliation::DatasetReconciliationWorkflow,
    kaggle_import::KaggleImportWorkflow, lake_ingestion::LakeIngestionWorkflow,
    query_execution::QueryExecutionWorkflow, google_drive_import::GoogleDriveImportWorkflow,
    JOB_TASK_QUEUE,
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
    learnsql_api::services::object_storage::ensure_bucket()
        .await
        .map_err(std::io::Error::other)?;

    let runtime = CoreRuntime::new_assume_tokio(
        RuntimeOptions::builder()
            .telemetry_options(TelemetryOptions::builder().build())
            .build()?,
    )?;
    let connection = Connection::connect(
        ConnectionOptions::new(Url::from_str(&temporal_address)?)
            .identity("learnsql-worker".to_string())
            .build(),
    )
    .await?;
    let client = Client::new(connection, ClientOptions::new(&temporal_namespace).build())?;
    let options = WorkerOptions::new(JOB_TASK_QUEUE)
        .register_workflow::<KaggleImportWorkflow>()?
        .register_workflow::<GoogleDriveImportWorkflow>()?
        .register_workflow::<LakeIngestionWorkflow>()?
        .register_workflow::<DatasetReconciliationWorkflow>()?
        .register_workflow::<QueryExecutionWorkflow>()?
        .register_activities(JobActivities::new(pool))
        .build();
    let mut worker = Worker::new(&runtime, client, options)?;
    info!(task_queue = JOB_TASK_QUEUE, %temporal_address, %temporal_namespace, "Temporal worker started");
    worker.run().await?;
    Ok(())
}
