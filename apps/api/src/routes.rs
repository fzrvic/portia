use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use uuid::Uuid;

use serde::Deserialize;
use crate::models::{
    CreateDatasetReq, CreateEnvironmentReq, CreateWorkspaceReq, DataEnvironment, Dataset,
    ExecuteSqliteReq, QueryEngine, QueryExecution, QueryExecutionEvent, Storage, User, Workspace,
};
use crate::AppState;

/// GET /api/auth/me - Return active default user & workspace
pub async fn get_me_handler(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let user = sqlx::query_as::<_, User>("SELECT * FROM users ORDER BY created_at LIMIT 1")
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let user = match user {
        Some(u) => u,
        None => return Err((StatusCode::NOT_FOUND, "No default user found".to_string())),
    };

    let workspaces = sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces WHERE user_id = $1 ORDER BY created_at")
        .bind(user.id)
        .fetch_all(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({
        "user": user,
        "workspaces": workspaces,
    })))
}

/// GET /api/workspaces - List all workspaces
pub async fn list_workspaces_handler(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<Workspace>>, (StatusCode, String)> {
    let workspaces = sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces ORDER BY created_at DESC")
        .fetch_all(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(workspaces))
}

/// POST /api/workspaces - Create a new workspace
pub async fn create_workspace_handler(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateWorkspaceReq>,
) -> Result<Json<Workspace>, (StatusCode, String)> {
    // Get default user
    let user = sqlx::query_as::<_, User>("SELECT * FROM users ORDER BY created_at LIMIT 1")
        .fetch_one(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let slug = payload.name.to_lowercase().replace(' ', "-");
    let workspace = sqlx::query_as::<_, Workspace>(
        "INSERT INTO workspaces (user_id, name, slug, description) VALUES ($1, $2, $3, $4) RETURNING *"
    )
    .bind(user.id)
    .bind(&payload.name)
    .bind(&slug)
    .bind(&payload.description)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Create default engine & storage unit for this workspace
    let engine = sqlx::query_as::<_, QueryEngine>(
        "INSERT INTO query_engines (workspace_id, name, engine_type, config) VALUES ($1, $2, $3, $4) RETURNING *"
    )
    .bind(workspace.id)
    .bind("Local DuckDB WASM Engine")
    .bind("DUCKDB_WASM")
    .bind(serde_json::json!({"version": "1.33.1"}))
    .fetch_one(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let _storage = sqlx::query_as::<_, Storage>(
        "INSERT INTO storages (workspace_id, engine_id, name, storage_type, config) VALUES ($1, $2, $3, $4, $5) RETURNING *"
    )
    .bind(workspace.id)
    .bind(engine.id)
    .bind("In-Browser VFS Storage")
    .bind("LOCAL_VFS")
    .bind(serde_json::json!({"type": "indexeddb"}))
    .fetch_one(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(workspace))
}

/// GET /api/workspaces/:id - Get workspace details with connected engines, storages, datasets
pub async fn get_workspace_details_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let workspace = sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let ws = match workspace {
        Some(w) => w,
        None => return Err((StatusCode::NOT_FOUND, "Workspace not found".to_string())),
    };

    let engines = sqlx::query_as::<_, QueryEngine>("SELECT * FROM query_engines WHERE workspace_id = $1")
        .bind(id)
        .fetch_all(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let storages = sqlx::query_as::<_, Storage>("SELECT * FROM storages WHERE workspace_id = $1")
        .bind(id)
        .fetch_all(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let datasets = sqlx::query_as::<_, Dataset>("SELECT * FROM datasets WHERE workspace_id = $1 ORDER BY created_at DESC")
        .bind(id)
        .fetch_all(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({
        "workspace": ws,
        "engines": engines,
        "storages": storages,
        "datasets": datasets,
    })))
}

/// GET /api/workspaces/:id/datasets - List datasets for workspace
pub async fn list_workspace_datasets_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<Dataset>>, (StatusCode, String)> {
    let datasets = sqlx::query_as::<_, Dataset>("SELECT * FROM datasets WHERE workspace_id = $1 ORDER BY created_at DESC")
        .bind(id)
        .fetch_all(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(datasets))
}

/// POST /api/workspaces/:id/datasets - Create dataset in workspace
pub async fn create_workspace_dataset_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Json(payload): Json<CreateDatasetReq>,
) -> Result<Json<Dataset>, (StatusCode, String)> {
    let dataset = sqlx::query_as::<_, Dataset>(
        "INSERT INTO datasets (workspace_id, storage_id, name, source_type, uri_or_path, table_count) VALUES ($1, $2, $3, $4, $5, $6) RETURNING *"
    )
    .bind(id)
    .bind(payload.storage_id)
    .bind(&payload.name)
    .bind(&payload.source_type)
    .bind(&payload.uri_or_path)
    .bind(payload.table_count.unwrap_or(0))
    .fetch_one(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(dataset))
}

/// GET /api/workspaces/:id/executions - Get recent query executions for workspace
pub async fn list_workspace_executions_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<QueryExecution>>, (StatusCode, String)> {
    let executions = sqlx::query_as::<_, QueryExecution>(
        "SELECT * FROM query_executions WHERE workspace_id = $1 ORDER BY executed_at DESC LIMIT 50"
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(executions))
}

/// POST /api/workspaces/:id/executions - Log query execution
pub async fn create_query_execution_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Json(payload): Json<QueryExecutionEvent>,
) -> Result<Json<QueryExecution>, (StatusCode, String)> {
    let execution_id = if payload.id != Uuid::nil() { payload.id } else { Uuid::new_v4() };

    let execution = sqlx::query_as::<_, QueryExecution>(
        "INSERT INTO query_executions (id, workspace_id, query_engine_id, dataset_id, sql_text, status, execution_time_ms, row_count, error_message) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING *"
    )
    .bind(execution_id)
    .bind(id)
    .bind(payload.query_engine_id)
    .bind(payload.dataset_id)
    .bind(&payload.sql_text)
    .bind(&payload.status)
    .bind(payload.execution_time_ms)
    .bind(payload.row_count)
    .bind(&payload.error_message)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Broadcast WebSocket event
    let event = QueryExecutionEvent {
        id: execution.id,
        workspace_id: execution.workspace_id,
        query_engine_id: execution.query_engine_id,
        dataset_id: execution.dataset_id,
        sql_text: execution.sql_text.clone(),
        status: execution.status.clone(),
        execution_time_ms: execution.execution_time_ms,
        row_count: execution.row_count,
        error_message: execution.error_message.clone(),
    };
    let _ = state.tx.send(event);

    Ok(Json(execution))
}

/// WS /ws/workspaces/:workspace_id - Real-time query execution telemetry WebSocket
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    Path(workspace_id): Path<Uuid>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws_socket(socket, workspace_id, state))
}

async fn handle_ws_socket(socket: WebSocket, workspace_id: Uuid, state: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.tx.subscribe();

    // Task to send broadcasted execution events to WebSocket client
    let mut send_task = tokio::spawn(async move {
        while let Ok(event) = rx.recv().await {
            if event.workspace_id == workspace_id {
                if let Ok(msg_text) = serde_json::to_string(&event) {
                    if sender.send(Message::Text(msg_text)).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    // Task to process incoming WebSocket messages from client
    let pool = state.pool.clone();
    let tx = state.tx.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = receiver.next().await {
            if let Ok(event) = serde_json::from_str::<QueryExecutionEvent>(&text) {
                let execution_id = if event.id != Uuid::nil() { event.id } else { Uuid::new_v4() };

                // Log or update execution in database
                let result = sqlx::query_as::<_, QueryExecution>(
                    "INSERT INTO query_executions (id, workspace_id, query_engine_id, dataset_id, sql_text, status, execution_time_ms, row_count, error_message)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                     ON CONFLICT (id) DO UPDATE SET status = EXCLUDED.status, execution_time_ms = EXCLUDED.execution_time_ms, row_count = EXCLUDED.row_count, error_message = EXCLUDED.error_message
                     RETURNING *"
                )
                .bind(execution_id)
                .bind(workspace_id)
                .bind(event.query_engine_id)
                .bind(event.dataset_id)
                .bind(&event.sql_text)
                .bind(&event.status)
                .bind(event.execution_time_ms)
                .bind(event.row_count)
                .bind(&event.error_message)
                .fetch_one(&pool)
                .await;

                if let Ok(exec) = result {
                    let broadcast_evt = QueryExecutionEvent {
                        id: exec.id,
                        workspace_id: exec.workspace_id,
                        query_engine_id: exec.query_engine_id,
                        dataset_id: exec.dataset_id,
                        sql_text: exec.sql_text,
                        status: exec.status,
                        execution_time_ms: exec.execution_time_ms,
                        row_count: exec.row_count,
                        error_message: exec.error_message,
                    };
                    let _ = tx.send(broadcast_evt);
                }
            }
        }
    });

    tokio::select! {
        _ = (&mut send_task) => recv_task.abort(),
        _ = (&mut recv_task) => send_task.abort(),
    };
}

#[derive(Debug, Deserialize)]
pub struct LoadDatasetReq {
    pub dataset_id: String,
}

/// GET /api/datasets/:dataset_id/download - Download raw dataset .sqlite file bytes
pub async fn download_dataset_handler(
    Path(dataset_id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let p1 = format!("./data/templates/{}.db", dataset_id);
    let p2 = format!("./apps/api/data/templates/{}.db", dataset_id);

    let path = if std::path::Path::new(&p1).exists() {
        p1
    } else if std::path::Path::new(&p2).exists() {
        p2
    } else {
        return Err((StatusCode::NOT_FOUND, format!("Dataset template '{}' not found", dataset_id)));
    };

    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => return Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    };

    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("application/x-sqlite3"),
    );
    let disposition = format!("attachment; filename=\"{}.sqlite\"", dataset_id);
    if let Ok(val) = axum::http::HeaderValue::from_str(&disposition) {
        headers.insert(axum::http::header::CONTENT_DISPOSITION, val);
    }

    Ok((headers, bytes))
}

/// POST /api/workspaces/:id/environments/:env_id/load-dataset - DataLoader provisions dataset into Data Repository
pub async fn load_environment_dataset_handler(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, env_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<LoadDatasetReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let env = sqlx::query_as::<_, DataEnvironment>(
        "SELECT * FROM data_environments WHERE id = $1 AND workspace_id = $2"
    )
    .bind(env_id)
    .bind(workspace_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let env = match env {
        Some(e) => e,
        None => return Err((StatusCode::NOT_FOUND, "Data Environment not found".to_string())),
    };

    let env_uuid = env.config.get("env_uuid")
        .and_then(|v| v.as_str())
        .unwrap_or(&env.id.to_string())
        .to_string();

    let target_dir = format!("./data/env_storage/{}", env_uuid);
    let _ = std::fs::create_dir_all(&target_dir);

    let p1 = format!("./data/templates/{}.db", payload.dataset_id);
    let p2 = format!("./apps/api/data/templates/{}.db", payload.dataset_id);
    let template_path = [p1, p2].into_iter().find(|path| std::path::Path::new(path).exists());
    let extension = if env.provider_type == "DUCKDB" { "duckdb" } else { "db" };
    let target_file = format!("{}/{}.{}", target_dir, payload.dataset_id, extension);
    crate::storage::provision_environment_database(
        &env.provider_type,
        template_path.as_deref().map(std::path::Path::new),
        std::path::Path::new(&target_file),
    )
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;

    let mut new_config = env.config.clone();
    new_config["db_path"] = serde_json::json!(target_file);
    new_config["active_dataset_id"] = serde_json::json!(payload.dataset_id);

    let _updated_env = sqlx::query_as::<_, DataEnvironment>(
        "UPDATE data_environments SET config = $1 WHERE id = $2 RETURNING *"
    )
    .bind(&new_config)
    .bind(env_id)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({
        "success": true,
        "dataset_id": payload.dataset_id,
        "db_path": target_file
    })))
}

/// GET /api/workspaces/:id/environments - List data environments for workspace
pub async fn list_data_environments_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<DataEnvironment>>, (StatusCode, String)> {
    let envs = sqlx::query_as::<_, DataEnvironment>(
        "SELECT * FROM data_environments WHERE workspace_id = $1 ORDER BY created_at ASC"
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(envs))
}

/// POST /api/workspaces/:id/environments - Create data environment with UUID isolated storage
pub async fn create_data_environment_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Json(payload): Json<CreateEnvironmentReq>,
) -> Result<Json<DataEnvironment>, (StatusCode, String)> {
    let (engine_type, storage_type) = match payload.provider_type.as_str() {
        "DUCKDB" => ("DUCKDB_FILE", "BACKEND_FILE"),
        "SQLITE" => ("SQLITE_FILE", "BACKEND_FILE"),
        _ => ("CUSTOM_ENGINE", "CUSTOM_STORAGE"),
    };

    let mut config = payload.config.unwrap_or(serde_json::json!({}));

    let env_uuid = Uuid::new_v4();
    let target_dir = format!("./data/env_storage/{}", env_uuid);
    let _ = std::fs::create_dir_all(&target_dir);

    let dataset_id = config.get("dataset_id")
        .and_then(|v| v.as_str())
        .unwrap_or("chinook")
        .to_string();

    if !matches!(payload.provider_type.as_str(), "DUCKDB" | "SQLITE") {
        return Err((StatusCode::BAD_REQUEST, "Unsupported environment provider".to_string()));
    }

    let p1 = format!("./data/templates/{}.db", dataset_id);
    let p2 = format!("./apps/api/data/templates/{}.db", dataset_id);
    let template_path = [p1, p2].into_iter().find(|path| std::path::Path::new(path).exists());
    let extension = if payload.provider_type == "DUCKDB" { "duckdb" } else { "db" };
    let target_file = format!("{}/{}.{}", target_dir, dataset_id, extension);
    crate::storage::provision_environment_database(
        &payload.provider_type,
        template_path.as_deref().map(std::path::Path::new),
        std::path::Path::new(&target_file),
    )
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;

    config["db_path"] = serde_json::json!(target_file);
    config["env_uuid"] = serde_json::json!(env_uuid.to_string());
    config["active_dataset_id"] = serde_json::json!(dataset_id);

    let env = sqlx::query_as::<_, DataEnvironment>(
        "INSERT INTO data_environments (workspace_id, name, provider_type, engine_type, storage_type, config) VALUES ($1, $2, $3, $4, $5, $6) RETURNING *"
    )
    .bind(id)
    .bind(&payload.name)
    .bind(&payload.provider_type)
    .bind(engine_type)
    .bind(storage_type)
    .bind(&config)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(env))
}

/// GET /api/workspaces/:id/environments/:env_id/schema - Introspect and return remote environment schema tables & columns
pub async fn get_sqlite_environment_schema_handler(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, env_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let env = sqlx::query_as::<_, DataEnvironment>(
        "SELECT * FROM data_environments WHERE id = $1 AND workspace_id = $2"
    )
    .bind(env_id)
    .bind(workspace_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let env = match env {
        Some(e) => e,
        None => return Err((StatusCode::NOT_FOUND, "Data Environment not found".to_string())),
    };

    let db_path = env.config.get("db_path")
        .and_then(|v| v.as_str())
        .unwrap_or("./data/templates/chinook.db");

    if env.provider_type == "DUCKDB" {
        // Introspect DuckDB schema via duckdb crate
        let conn = match duckdb::Connection::open(db_path) {
            Ok(c) => c,
            Err(_) => match duckdb::Connection::open_in_memory() {
                Ok(c) => c,
                Err(e) => return Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
            },
        };

        let mut stmt = match conn.prepare("SELECT table_name FROM information_schema.tables WHERE table_schema NOT IN ('information_schema', 'pg_catalog') ORDER BY table_name") {
            Ok(s) => s,
            Err(e) => return Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
        };

        let table_names: Vec<String> = match stmt.query_map([], |row| row.get(0)) {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(e) => return Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
        };

        let mut tables_res = Vec::new();
        for table in table_names {
            let count_query = format!("SELECT COUNT(*) FROM \"{}\"", table);
            let row_count: i64 = conn.query_row(&count_query, [], |r| r.get(0)).unwrap_or(0);

            let cols_query = format!("SELECT column_name, data_type FROM information_schema.columns WHERE table_name = '{}'", table);
            let mut cols_stmt = match conn.prepare(&cols_query) {
                Ok(s) => s,
                Err(_) => continue,
            };

            let columns: Vec<serde_json::Value> = cols_stmt.query_map([], |row| {
                let col_name: String = row.get(0)?;
                let col_type: String = row.get(1)?;
                Ok(serde_json::json!({
                    "name": col_name,
                    "type": col_type,
                    "primaryKey": false
                }))
            })
            .map(|iter| iter.filter_map(|r| r.ok()).collect())
            .unwrap_or_default();

            tables_res.push(serde_json::json!({
                "name": table,
                "rowCount": row_count,
                "columns": columns
            }));
        }

        return Ok(Json(serde_json::Value::Array(tables_res)));
    }

    // Default SQLite schema introspection
    let conn = match rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(c) => c,
        Err(err) => {
            return Err((StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to open SQLite database at '{}': {}", db_path, err)));
        }
    };

    let mut stmt = match conn.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name") {
        Ok(s) => s,
        Err(err) => return Err((StatusCode::INTERNAL_SERVER_ERROR, err.to_string())),
    };

    let table_names: Vec<String> = match stmt.query_map([], |row| row.get(0)) {
        Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
        Err(err) => return Err((StatusCode::INTERNAL_SERVER_ERROR, err.to_string())),
    };

    let mut tables_res = Vec::new();

    for table in table_names {
        let count_query = format!("SELECT COUNT(*) FROM \"{}\"", table);
        let row_count: i64 = conn.query_row(&count_query, [], |r| r.get(0)).unwrap_or(0);

        let pragma_query = format!("PRAGMA table_info(\"{}\")", table);
        let mut pragma_stmt = match conn.prepare(&pragma_query) {
            Ok(s) => s,
            Err(_) => continue,
        };

        let columns: Vec<serde_json::Value> = pragma_stmt.query_map([], |row| {
            let col_name: String = row.get(1)?;
            let col_type: String = row.get(2)?;
            let pk: i32 = row.get(5)?;
            Ok(serde_json::json!({
                "name": col_name,
                "type": col_type,
                "primaryKey": pk > 0
            }))
        })
        .map(|iter| iter.filter_map(|r| r.ok()).collect())
        .unwrap_or_default();

        tables_res.push(serde_json::json!({
            "name": table,
            "rowCount": row_count,
            "columns": columns
        }));
    }

    Ok(Json(serde_json::Value::Array(tables_res)))
}

/// POST /api/workspaces/:id/environments/:env_id/query - Execute SQL on remote environment (DuckDB or SQLite)
pub async fn execute_sqlite_environment_query_handler(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, env_id)): Path<(Uuid, Uuid)>,
    Json(payload): Json<ExecuteSqliteReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let env = sqlx::query_as::<_, DataEnvironment>(
        "SELECT * FROM data_environments WHERE id = $1 AND workspace_id = $2"
    )
    .bind(env_id)
    .bind(workspace_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let env = match env {
        Some(e) => e,
        None => return Err((StatusCode::NOT_FOUND, "Data Environment not found".to_string())),
    };

    let db_path = env.config.get("db_path")
        .and_then(|v| v.as_str())
        .unwrap_or("./data/sample.sqlite");

    let start_time = std::time::Instant::now();

    // Execute via DuckDB engine if DUCKDB provider
    if env.provider_type == "DUCKDB" {
        let conn = match duckdb::Connection::open(db_path) {
            Ok(c) => c,
            Err(_) => match duckdb::Connection::open_in_memory() {
                Ok(c) => c,
                Err(err) => {
                    let elapsed = start_time.elapsed().as_secs_f64() * 1000.0;
                    return Ok(Json(serde_json::json!({
                        "columns": [],
                        "rows": [],
                        "executionTimeMs": (elapsed * 100.0).round() / 100.0,
                        "rowCount": 0,
                        "error": err.to_string()
                    })));
                }
            },
        };

        let mut stmt = match conn.prepare(&payload.sql_text) {
            Ok(s) => s,
            Err(err) => {
                let elapsed = start_time.elapsed().as_secs_f64() * 1000.0;
                return Ok(Json(serde_json::json!({
                    "columns": [],
                    "rows": [],
                    "executionTimeMs": (elapsed * 100.0).round() / 100.0,
                    "rowCount": 0,
                    "error": err.to_string()
                })));
            }
        };

        let mut rows_iter = match stmt.query([]) {
            Ok(r) => r,
            Err(err) => {
                let elapsed = start_time.elapsed().as_secs_f64() * 1000.0;
                return Ok(Json(serde_json::json!({
                    "columns": [],
                    "rows": [],
                    "executionTimeMs": (elapsed * 100.0).round() / 100.0,
                    "rowCount": 0,
                    "error": err.to_string()
                })));
            }
        };

        let mut result_rows: Vec<serde_json::Value> = Vec::new();
        let col_count = rows_iter.as_ref().map(|r| r.column_count()).unwrap_or(0);
        let col_names: Vec<String> = (0..col_count)
            .map(|i| rows_iter.as_ref().unwrap().column_name(i).unwrap_or(&format!("col_{}", i)).to_string())
            .collect();

        while let Ok(Some(row)) = rows_iter.next() {
            let mut row_map = serde_json::Map::new();
            for (idx, col_name) in col_names.iter().enumerate() {
                let val: serde_json::Value = match row.get_ref(idx) {
                    Ok(duckdb::types::ValueRef::Null) => serde_json::Value::Null,
                    Ok(duckdb::types::ValueRef::Int(i)) => serde_json::json!(i),
                    Ok(duckdb::types::ValueRef::BigInt(i)) => serde_json::json!(i),
                    Ok(duckdb::types::ValueRef::Float(f)) => serde_json::json!(f),
                    Ok(duckdb::types::ValueRef::Double(f)) => serde_json::json!(f),
                    Ok(duckdb::types::ValueRef::Text(t)) => serde_json::json!(String::from_utf8_lossy(t)),
                    Ok(duckdb::types::ValueRef::Boolean(b)) => serde_json::json!(b),
                    Ok(_) => serde_json::Value::Null,
                    Err(_) => serde_json::Value::Null,
                };
                row_map.insert(col_name.clone(), val);
            }
            result_rows.push(serde_json::Value::Object(row_map));
        }

        let elapsed = start_time.elapsed().as_secs_f64() * 1000.0;
        let row_count = result_rows.len();

        return Ok(Json(serde_json::json!({
            "columns": col_names,
            "rows": result_rows,
            "executionTimeMs": (elapsed * 100.0).round() / 100.0,
            "rowCount": row_count
        })));
    }

    // Execute query via rusqlite for SQLITE provider
    let conn = match rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(c) => c,
        Err(err) => {
            let elapsed = start_time.elapsed().as_secs_f64() * 1000.0;
            return Ok(Json(serde_json::json!({
                "columns": [],
                "rows": [],
                "executionTimeMs": (elapsed * 100.0).round() / 100.0,
                "rowCount": 0,
                "error": format!("Failed to open backend SQLite file at '{}': {}", db_path, err)
            })));
        }
    };

    let mut stmt = match conn.prepare(&payload.sql_text) {
        Ok(s) => s,
        Err(err) => {
            let elapsed = start_time.elapsed().as_secs_f64() * 1000.0;
            return Ok(Json(serde_json::json!({
                "columns": [],
                "rows": [],
                "executionTimeMs": (elapsed * 100.0).round() / 100.0,
                "rowCount": 0,
                "error": err.to_string()
            })));
        }
    };

    let col_names: Vec<String> = stmt.column_names().into_iter().map(|s| s.to_string()).collect();

    let mut rows_iter = match stmt.query([]) {
        Ok(r) => r,
        Err(err) => {
            let elapsed = start_time.elapsed().as_secs_f64() * 1000.0;
            return Ok(Json(serde_json::json!({
                "columns": [],
                "rows": [],
                "executionTimeMs": (elapsed * 100.0).round() / 100.0,
                "rowCount": 0,
                "error": err.to_string()
            })));
        }
    };

    let mut result_rows: Vec<serde_json::Value> = Vec::new();
    while let Ok(Some(row)) = rows_iter.next() {
        let mut row_map = serde_json::Map::new();
        for (idx, col_name) in col_names.iter().enumerate() {
            let val: serde_json::Value = match row.get_ref(idx) {
                Ok(rusqlite::types::ValueRef::Null) => serde_json::Value::Null,
                Ok(rusqlite::types::ValueRef::Integer(i)) => serde_json::json!(i),
                Ok(rusqlite::types::ValueRef::Real(f)) => serde_json::json!(f),
                Ok(rusqlite::types::ValueRef::Text(t)) => serde_json::json!(String::from_utf8_lossy(t)),
                Ok(rusqlite::types::ValueRef::Blob(b)) => serde_json::json!(format!("<Blob {} bytes>", b.len())),
                Err(_) => serde_json::Value::Null,
            };
            row_map.insert(col_name.clone(), val);
        }
        result_rows.push(serde_json::Value::Object(row_map));
    }

    let elapsed = start_time.elapsed().as_secs_f64() * 1000.0;
    let row_count = result_rows.len();

    Ok(Json(serde_json::json!({
        "columns": col_names,
        "rows": result_rows,
        "executionTimeMs": (elapsed * 100.0).round() / 100.0,
        "rowCount": row_count
    })))
}
