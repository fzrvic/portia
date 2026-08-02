use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use chrono::{DateTime, Utc};

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct Workspace {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct QueryEngine {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub engine_type: String, // 'DUCKDB_WASM', 'PRESTO'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct Storage {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub engine_id: Option<Uuid>,
    pub name: String,
    pub storage_type: String, // 'LOCAL_VFS', 'S3'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct Dataset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub storage_id: Option<Uuid>,
    pub name: String,
    pub source_type: String, // 'SQLITE', 'CSV'
    pub uri_or_path: String,
    pub table_count: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct QueryExecution {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub query_engine_id: Option<Uuid>,
    pub dataset_id: Option<Uuid>,
    pub sql_text: String,
    pub status: String, // 'RUNNING', 'COMPLETED', 'FAILED'
    pub execution_time_ms: Option<f64>,
    pub row_count: Option<i32>,
    pub error_message: Option<String>,
    pub executed_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateWorkspaceReq {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDatasetReq {
    pub name: String,
    pub source_type: String,
    pub uri_or_path: String,
    pub table_count: Option<i32>,
    pub storage_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct DataEnvironment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub provider_type: String, // 'LOCAL', 'SQLITE'
    pub engine_type: String,   // 'DUCKDB_WASM', 'SQLITE_FILE'
    pub storage_type: String,  // 'LOCAL_VFS', 'BACKEND_FILE'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateEnvironmentReq {
    pub name: String,
    pub provider_type: String, // 'LOCAL', 'SQLITE'
    pub config: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct ExecuteSqliteReq {
    pub sql_text: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct QueryExecutionEvent {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub query_engine_id: Option<Uuid>,
    pub dataset_id: Option<Uuid>,
    pub sql_text: String,
    pub status: String,
    pub execution_time_ms: Option<f64>,
    pub row_count: Option<i32>,
    pub error_message: Option<String>,
}
