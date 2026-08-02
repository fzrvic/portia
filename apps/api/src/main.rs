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

use models::{DataEnvironment, QueryEngine, QueryExecutionEvent, Storage, User, Workspace};
use routes::{
    create_data_environment_handler, create_query_execution_handler,
    create_workspace_dataset_handler, create_workspace_handler, download_dataset_handler,
    execute_sqlite_environment_query_handler, get_me_handler,
    get_sqlite_environment_schema_handler, get_workspace_details_handler,
    list_data_environments_handler, list_workspace_datasets_handler,
    list_workspace_executions_handler, list_workspaces_handler, load_environment_dataset_handler,
    ws_handler,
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
        .route("/api/datasets/:dataset_id/download", get(download_dataset_handler))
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
            "/api/workspaces/:id/environments",
            get(list_data_environments_handler).post(create_data_environment_handler),
        )
        .route(
            "/api/workspaces/:id/environments/:env_id/schema",
            get(get_sqlite_environment_schema_handler),
        )
        .route(
            "/api/workspaces/:id/environments/:env_id/load-dataset",
            axum::routing::post(load_environment_dataset_handler),
        )
        .route(
            "/api/workspaces/:id/environments/:env_id/query",
            axum::routing::post(execute_sqlite_environment_query_handler),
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
        println!("🌱 Seeding default Dev User, Workspace, and Data Environments...");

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

        // Seed 1: Local DuckDB WASM Data Environment
        let _local_env = sqlx::query_as::<_, DataEnvironment>(
            "INSERT INTO data_environments (workspace_id, name, provider_type, engine_type, storage_type, config) VALUES ($1, $2, $3, $4, $5, $6) RETURNING *"
        )
        .bind(workspace.id)
        .bind("Local DuckDB WASM Environment")
        .bind("LOCAL")
        .bind("DUCKDB_WASM")
        .bind("LOCAL_VFS")
        .bind(serde_json::json!({"note": "Client-side processing engine & in-browser VFS storage"}))
        .fetch_one(pool)
        .await?;

        // Helper to seed isolated SQLite Environment
        let datasets = [
            ("chinook", "Chinook Music Store (SQLite)"),
            ("northwind", "Northwind Traders (SQLite)"),
            ("ecommerce", "Global E-Commerce Analytics (SQLite)"),
        ];

        for (dataset_id, env_name) in datasets {
            let env_uuid = uuid::Uuid::new_v4();
            let target_dir = format!("./data/env_storage/{}", env_uuid);
            let _ = std::fs::create_dir_all(&target_dir);

            let template_p1 = format!("./data/templates/{}.db", dataset_id);
            let template_p2 = format!("./apps/api/data/templates/{}.db", dataset_id);
            let template_path = if std::path::Path::new(&template_p1).exists() {
                template_p1
            } else {
                template_p2
            };

            let target_file = format!("{}/{}.db", target_dir, dataset_id);

            if std::path::Path::new(&template_path).exists() {
                let _ = std::fs::copy(&template_path, &target_file);
            }

            let _sqlite_env = sqlx::query_as::<_, DataEnvironment>(
                "INSERT INTO data_environments (workspace_id, name, provider_type, engine_type, storage_type, config) VALUES ($1, $2, $3, $4, $5, $6) RETURNING *"
            )
            .bind(workspace.id)
            .bind(env_name)
            .bind("SQLITE")
            .bind("SQLITE_FILE")
            .bind("BACKEND_FILE")
            .bind(serde_json::json!({
                "db_path": target_file,
                "env_uuid": env_uuid.to_string(),
                "dataset_id": dataset_id
            }))
            .fetch_one(pool)
            .await?;
        }

        println!("✅ Seeding complete! User ID: {}, Workspace ID: {}", user.id, workspace.id);
    }

    Ok(())
}
