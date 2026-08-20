use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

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
    pub engine_type: String, // 'DUCKDB'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct Storage {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub engine_id: Option<Uuid>,
    pub name: String,
    pub storage_type: String, // 'BACKEND_FILE', 'S3'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct RawAsset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub source_type: String,
    pub original_path: String,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct RawFile {
    pub id: Uuid,
    pub raw_asset_id: Uuid,
    pub relative_path: String,
    pub format: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct LakeTable {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_file_id: Option<Uuid>,
    pub source_table_name: Option<String>,
    pub name: String,
    pub row_count: i64,
    pub schema_json: serde_json::Value,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

/// Producer lineage for a canonical Lake table. Kept separate from `LakeTable`
/// so existing list APIs stay backward compatible.
#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct LakeTableOrigin {
    pub lake_table_id: Uuid,
    pub producer_type: String,
    pub producer_id: Option<Uuid>,
    pub producer_revision_id: Option<Uuid>,
    pub materialization_run_id: Option<Uuid>,
    pub source_relation: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct Dataset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    #[sqlx(default)]
    pub table_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct LakeImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub raw_file_ids: serde_json::Value,
    pub table_names: serde_json::Value,
    pub created_table_ids: serde_json::Value,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct DatasetReconciliationJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub dataset_id: Uuid,
    pub operation: String,
    pub requested_name: Option<String>,
    pub requested_description: Option<String>,
    pub requested_table_ids: serde_json::Value,
    pub workflow_id: String,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct QueryExecution {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Option<Uuid>,
    pub query_engine_id: Option<Uuid>,
    pub sql_text: String,
    pub purpose: String, // 'EDITOR', 'PREVIEW'
    pub status: String,  // 'QUEUED', 'RUNNING', 'COMPLETED', 'FAILED', 'CANCELLED'
    pub execution_time_ms: Option<f64>,
    pub row_count: Option<i32>,
    pub error_message: Option<String>,
    pub cancel_requested: bool,
    pub executed_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct DatasetImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_asset_id: Option<Uuid>,
    pub status: String,
    pub dataset_ref: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub bytes_downloaded: i64,
    pub max_bytes: i64,
    pub terms_acknowledged_at: DateTime<Utc>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct GoogleDriveImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_asset_id: Option<Uuid>,
    pub status: String,
    pub file_id: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub bytes_downloaded: i64,
    pub max_bytes: i64,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct DataEnvironment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub provider_type: String, // 'DUCKDB', 'SQLITE'
    pub engine_type: String,   // 'DUCKDB_FILE', 'SQLITE_FILE'
    pub storage_type: String,  // 'BACKEND_FILE'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}
