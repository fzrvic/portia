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
pub struct Dataset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub storage_id: Option<Uuid>,
    pub name: String,
    pub description: Option<String>,
    pub source_type: String, // 'SQLITE', 'CSV'
    pub uri_or_path: String,
    pub table_count: i32,
    pub source_metadata: serde_json::Value,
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
    pub raw_file_id: Uuid,
    pub source_table_name: Option<String>,
    pub name: String,
    pub row_count: i64,
    pub schema_json: serde_json::Value,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct RepositoryDataset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub table_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
}
// Kept only so deprecated internal helpers can compile until the next cleanup;
// no routes or migrations expose this legacy shape.
#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct WarehouseDataset { pub id: Uuid, pub workspace_id: Uuid, pub name: String, pub description: Option<String>, pub table_ids: serde_json::Value, pub created_at: DateTime<Utc> }
#[derive(Debug, Deserialize)]
pub struct CreateWarehouseDatasetReq { pub name: String, pub description: Option<String>, pub lake_table_ids: Vec<Uuid> }
#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct WarehouseLoad { pub id: Uuid, pub warehouse_dataset_id: Uuid, pub environment_id: Uuid, pub provider_type: String, pub file_path: String, pub created_at: DateTime<Utc> }
#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct WarehouseLoadJob { pub id: Uuid, pub workspace_id: Uuid, pub environment_id: Uuid, pub warehouse_dataset_id: Uuid, pub workflow_id: String, pub status: String, pub load_id: Option<Uuid>, pub error_message: Option<String>, pub created_at: DateTime<Utc>, pub started_at: Option<DateTime<Utc>>, pub completed_at: Option<DateTime<Utc>> }

#[derive(Debug, Deserialize)]
pub struct CreateLakeImportReq {
    pub raw_file_ids: Vec<Uuid>,
    pub table_names: std::collections::HashMap<Uuid, String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateRepositoryDatasetReq {
    pub name: String,
    pub description: Option<String>,
    pub lake_table_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct UpdateRepositoryDatasetReq { pub description: Option<String>, pub lake_table_ids: Vec<Uuid> }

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
    pub dataset_id: Option<Uuid>,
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

#[derive(Debug, Deserialize)]
pub struct CreateWorkspaceReq {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDatasetReq {
    pub name: String,
    pub description: Option<String>,
    pub source_type: String,
    pub uri_or_path: String,
    pub table_count: Option<i32>,
    pub storage_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct ImportDatasetReq {
    pub template_id: String,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDatasetReq {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateKaggleImportReq {
    pub dataset_ref: String,
    pub file_name: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub terms_acknowledged: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct KaggleFile {
    pub name: String,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct KaggleSearchResult {
    pub dataset_ref: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub url: String,
    pub license_name: Option<String>,
    pub version: Option<String>,
    pub files: Vec<KaggleFile>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct DatasetImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub dataset_id: Option<Uuid>,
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

#[derive(Debug, Deserialize)]
pub struct CreateEnvironmentReq {
    pub name: String,
    pub provider_type: String, // 'DUCKDB', 'SQLITE'
    pub config: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct ExecuteQueryReq {
    pub sql_text: String,
    pub purpose: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LoadDatasetReq {
    pub dataset_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnSchema {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: String,
    pub primary_key: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableSchema {
    pub name: String,
    pub row_count: i64,
    pub columns: Vec<ColumnSchema>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<serde_json::Value>,
    pub execution_time_ms: f64,
    pub row_count: usize,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
