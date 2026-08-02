mod models;
mod routes;

use axum::{
    routing::get,
    Router,
};
use sqlx::{postgres::PgPoolOptions, PgPool};
use std::{env, sync::Arc};
use tokio::sync::broadcast;
use tower_http::cors::{Any, CorsLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use models::{QueryEngine, QueryExecutionEvent, Storage, User, Workspace};
use routes::{
    create_query_execution_handler, create_workspace_dataset_handler, create_workspace_handler,
    get_me_handler, get_workspace_details_handler, list_workspace_datasets_handler,
    list_workspace_executions_handler, list_workspaces_handler, ws_handler,
};

pub struct AppState {
    pub pool: PgPool,
    pub tx: broadcast::Sender<QueryExecutionEvent>,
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

    println!("⚡ Connecting to PostgreSQL database at {} ...", database_url);

    let pool = match PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await
    {
        Ok(p) => p,
        Err(err) => {
            eprintln!("⚠️ Could not connect to PostgreSQL: {}", err);
            eprintln!("💡 Tip: Ensure PostgreSQL is running via `docker-compose up -d`!");
            return Err(err.into());
        }
    };

    println!("📦 Running PostgreSQL migrations...");
    sqlx::migrate!("./migrations").run(&pool).await?;

    // Seed default Dev User and Default Workspace if empty
    seed_default_data(&pool).await?;

    let (tx, _rx) = broadcast::channel::<QueryExecutionEvent>(100);

    let shared_state = Arc::new(AppState { pool, tx });

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/api/auth/me", get(get_me_handler))
        .route(
            "/api/workspaces",
            get(list_workspaces_handler).post(create_workspace_handler),
        )
        .route("/api/workspaces/:id", get(get_workspace_details_handler))
        .route(
            "/api/workspaces/:id/datasets",
            get(list_workspace_datasets_handler).post(create_workspace_dataset_handler),
        )
        .route(
            "/api/workspaces/:id/executions",
            get(list_workspace_executions_handler).post(create_query_execution_handler),
        )
        .route("/ws/workspaces/:workspace_id", get(ws_handler))
        .layer(cors)
        .with_state(shared_state);

    let addr = "0.0.0.0:4000";
    println!("🚀 LearnSQL Rust Backend running live at http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn seed_default_data(pool: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    let user_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await?;

    if user_count.0 == 0 {
        println!("🌱 Seeding default Dev User and Default Workspace...");

        let user = sqlx::query_as::<_, User>(
            "INSERT INTO users (email, name) VALUES ($1, $2) RETURNING *",
        )
        .bind("developer@learnsql.io")
        .bind("Dev User")
        .fetch_one(pool)
        .await?;

        let workspace = sqlx::query_as::<_, Workspace>(
            "INSERT INTO workspaces (user_id, name, slug, description) VALUES ($1, $2, $3, $4) RETURNING *"
        )
        .bind(user.id)
        .bind("Default Workspace")
        .bind("default-workspace")
        .bind("Main interactive SQL workbench workspace")
        .fetch_one(pool)
        .await?;

        let engine = sqlx::query_as::<_, QueryEngine>(
            "INSERT INTO query_engines (workspace_id, name, engine_type, config) VALUES ($1, $2, $3, $4) RETURNING *"
        )
        .bind(workspace.id)
        .bind("Local DuckDB WASM Engine")
        .bind("DUCKDB_WASM")
        .bind(serde_json::json!({"version": "1.33.1"}))
        .fetch_one(pool)
        .await?;

        let _storage = sqlx::query_as::<_, Storage>(
            "INSERT INTO storages (workspace_id, engine_id, name, storage_type, config) VALUES ($1, $2, $3, $4, $5) RETURNING *"
        )
        .bind(workspace.id)
        .bind(engine.id)
        .bind("In-Browser VFS Storage")
        .bind("LOCAL_VFS")
        .bind(serde_json::json!({"type": "indexeddb"}))
        .fetch_one(pool)
        .await?;

        println!("✅ Seeding complete! User ID: {}, Workspace ID: {}", user.id, workspace.id);
    }

    Ok(())
}
