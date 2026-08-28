use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    application::ports::{
        dataset::DatasetReconciliationJobRecord as DatasetReconciliationJob,
        lake::LakeTableRecord as LakeTable,
    },
    domain::dbt::DbtTestDefinition,
};

#[derive(Debug, Deserialize)]
pub struct CreateDbtProjectReq {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDbtProjectReq {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDbtModelReq {
    pub name: String,
    pub path: String,
    pub lake_table_name: String,
    pub sql: String,
    #[serde(default)]
    pub tests: Vec<DbtTestDefinition>,
}

#[derive(Debug, Deserialize)]
pub struct CreateLakeTableFromQueryReq {
    pub name: String,
    pub execution_id: Uuid,
    pub dataset_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct CreateLakeTableFromQueryRes {
    pub lake_table: LakeTable,
    pub reconciliation_job: Option<DatasetReconciliationJob>,
}

#[derive(Debug, Deserialize)]
pub struct CreateLakeImportReq {
    pub raw_file_ids: Vec<Uuid>,
    pub table_names: std::collections::HashMap<Uuid, String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDatasetReq {
    pub name: String,
    pub description: Option<String>,
    pub lake_table_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UpdateDatasetReq {
    pub description: Option<String>,
    pub lake_table_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateWorkspaceReq {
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
