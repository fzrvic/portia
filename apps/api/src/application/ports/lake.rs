//! Lake persistence and jobs application port.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::{
    data_schema::RelationSchema,
    lake::{ImportedLakeTable, LakeProducer, LakeProducerType, LakeTableName, LakeTableStatus, LakeTable},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeTableRecord {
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

impl LakeTableRecord {
    /// Convert this record into a rich domain LakeTable aggregate root.
    pub fn to_domain(&self, origin: LakeProducer) -> Result<LakeTable, String> {
        let name = LakeTableName::new(&self.name)?;
        let schema = RelationSchema::from_lake_schema(&self.name, self.row_count, &self.schema_json)?;
        let status: LakeTableStatus = self.status.parse()?;
        Ok(LakeTable::new(
            self.id,
            self.workspace_id,
            name,
            schema,
            origin,
            self.row_count,
            status,
            self.created_at,
        ))
    }
}

impl From<&LakeTable> for LakeTableRecord {
    fn from(table: &LakeTable) -> Self {
        Self {
            id: table.id,
            workspace_id: table.workspace_id,
            raw_file_id: match &table.origin {
                LakeProducer::RawFile { raw_file_id } => Some(*raw_file_id),
                _ => None,
            },
            source_table_name: table.origin.source_relation().map(|s| s.to_string()),
            name: table.name.as_str().to_string(),
            row_count: table.row_count,
            schema_json: table.schema_json(),
            status: table.status.to_string(),
            created_at: table.created_at,
        }
    }
}

impl From<LakeTable> for LakeTableRecord {
    fn from(table: LakeTable) -> Self {
        (&table).into()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeTableOriginRecord {
    pub lake_table_id: Uuid,
    pub producer_type: String,
    pub producer_id: Option<Uuid>,
    pub producer_revision_id: Option<Uuid>,
    pub materialization_run_id: Option<Uuid>,
    pub source_relation: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl LakeTableOriginRecord {
    /// Convert this origin record into a rich domain LakeProducer enum.
    pub fn to_domain_producer(&self) -> Result<LakeProducer, String> {
        let ptype: LakeProducerType = self.producer_type.parse()?;
        match ptype {
            LakeProducerType::RawFile => Ok(LakeProducer::RawFile {
                raw_file_id: self.producer_id.unwrap_or_default(),
            }),
            LakeProducerType::Query => Ok(LakeProducer::QueryExport {
                execution_id: self.producer_id.unwrap_or_default(),
                source_table_name: self.source_relation.clone(),
            }),
            LakeProducerType::DbtModel => Ok(LakeProducer::DbtModel {
                project_id: None,
                model_id: self.producer_id,
                revision_id: self.producer_revision_id,
                materialization_run_id: self.materialization_run_id,
                source_relation: self.source_relation.clone(),
            }),
            LakeProducerType::Dataset => Ok(LakeProducer::RawFile {
                raw_file_id: self.producer_id.unwrap_or_default(),
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeImportJobRecord {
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

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeRepository: Send + Sync {
    async fn list_lake_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTableRecord>, String>;
    async fn find_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTableRecord>, String>;
    async fn find_lake_table_origin(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTableOriginRecord>, String>;
    async fn lake_table_name_exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String>;
    async fn create_lake_table_from_query_parquet(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        file_id: Uuid,
        table_name: String,
        parquet_path_str: String,
        execution_id: Uuid,
        file_size: i64,
        source_table_name: Option<String>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTableRecord, String>;
    async fn register_raw_file_table(
        &self,
        workspace_id: Uuid,
        raw_file_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTableRecord, String>;
    async fn cleanup_query_table(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        table_name: &str,
    ) -> Result<(), String>;
    async fn delete_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<(), String>, String>;
    async fn get_completed_query_execution_info(
        &self,
        workspace_id: Uuid,
        execution_id: Uuid,
    ) -> Result<Option<(String, String, String, Option<Uuid>)>, String>;
    async fn verify_lake_tables_exist(
        &self,
        workspace_id: Uuid,
        table_ids: &[Uuid],
    ) -> Result<bool, String>;
    async fn register_dbt_materialization(
        &self,
        workspace_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
        run_id: Uuid,
        name: &str,
        source_relation: &str,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTableRecord, String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeJobRepository: Send + Sync {
    async fn create_lake_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        workflow_id: String,
        raw_file_ids: Vec<Uuid>,
        table_names: std::collections::HashMap<Uuid, String>,
    ) -> Result<LakeImportJobRecord, String>;
    async fn fail_lake_import_job(&self, id: Uuid, error: &str) -> Result<(), String>;
    async fn get_lake_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJobRecord>, String>;
    async fn start_lake_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJobRecord>, String>;
    async fn complete_lake_import_job(
        &self,
        id: Uuid,
        created_table_ids: &[Uuid],
    ) -> Result<(), String>;
    async fn find_lake_import_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJobRecord>, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LakePromotionReceipt {
    pub imported_table: ImportedLakeTable,
    rollback_token: Option<String>,
}

impl LakePromotionReceipt {
    pub fn new(imported_table: ImportedLakeTable, rollback_token: Option<String>) -> Self {
        Self {
            imported_table,
            rollback_token,
        }
    }

    pub fn rollback_token(&self) -> Option<&str> {
        self.rollback_token.as_deref()
    }
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeCatalogManager: Send + Sync {
    async fn drop_table(
        &self,
        workspace_id: Uuid,
        table_name: &LakeTableName,
    ) -> Result<(), String>;
    async fn export_query_to_parquet(
        &self,
        provider: &str,
        db_path: &std::path::Path,
        sql: &str,
        export_path: &std::path::Path,
    ) -> Result<(), String>;
    async fn import_parquet_file(
        &self,
        workspace_id: Uuid,
        raw_file: &crate::application::ports::raw::RawFileRecord,
        table_name: &LakeTableName,
    ) -> Result<ImportedLakeTable, String>;
    async fn import_file(
        &self,
        workspace_id: Uuid,
        raw_file: &crate::application::ports::raw::RawFileRecord,
        requested_table_name: &LakeTableName,
    ) -> Result<Vec<ImportedLakeTable>, String>;
    async fn import_dbt_relation(
        &self,
        workspace_id: Uuid,
        import_path: &std::path::Path,
        relation_name: &str,
        lake_name: &LakeTableName,
        run_id: Uuid,
    ) -> Result<LakePromotionReceipt, String>;
    async fn rollback_dbt_promotion(
        &self,
        workspace_id: Uuid,
        lake_table_name: &LakeTableName,
        rollback_token: Option<&str>,
    ) -> Result<(), String>;
    async fn finalize_dbt_promotion(
        &self,
        workspace_id: Uuid,
        rollback_token: Option<&str>,
    ) -> Result<(), String>;
}

#[async_trait::async_trait]
pub trait LakeWorkflowLauncher: Send + Sync {
    async fn start_ingestion(&self, workspace_id: Uuid, job_id: Uuid) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::{LakeCatalogManager, LakeJobRepository, LakeRepository, LakeWorkflowLauncher};

    #[test]
    fn repository_contracts_support_trait_object_injection() {
        fn accepts_lake_repo(_: Option<&dyn LakeRepository>) {}
        fn accepts_job_repo(_: Option<&dyn LakeJobRepository>) {}
        fn accepts_catalog_manager(_: Option<&dyn LakeCatalogManager>) {}
        fn accepts_workflow_launcher(_: Option<&dyn LakeWorkflowLauncher>) {}
        accepts_lake_repo(None);
        accepts_job_repo(None);
        accepts_catalog_manager(None);
        accepts_workflow_launcher(None);
    }
}
