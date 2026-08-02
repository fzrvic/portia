mod models;
mod routes;
mod services;
mod storage;

use std::{env, sync::Arc};

use sqlx::{postgres::PgPoolOptions, PgPool};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use services::execution::JobManager;

pub struct AppState {
    pub pool: PgPool,
    pub jobs: JobManager,
}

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
    println!("⚡ Connecting to PostgreSQL database at {database_url} ...");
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
    let removed = services::environment::reconcile_legacy_environments(&pool).await?;
    if removed > 0 {
        println!("♻️ Replaced {removed} legacy browser-local environment(s)");
    }
    services::workspace::seed_default_data(&pool).await?;

    let jobs = JobManager::new(pool.clone());
    let recovered = jobs.recover().await?;
    if recovered > 0 {
        println!("♻️ Requeued {recovered} interrupted query job(s)");
    }
    let app = routes::router(Arc::new(AppState { pool, jobs }));
    let address = "0.0.0.0:4000";
    println!("🚀 LearnSQL Rust Backend running live at http://{address}");
    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
