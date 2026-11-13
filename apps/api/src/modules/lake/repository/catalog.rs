use super::super::model::ImportedLakeTable;
use super::super::model::LakeTableName;
use crate::modules::raw_assets::model::RawFile;
use std::path::Path;
use uuid::Uuid;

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
        db_path: &Path,
        sql: &str,
        export_path: &Path,
    ) -> Result<(), String>;
    async fn import_parquet_file(
        &self,
        workspace_id: Uuid,
        raw_file: &RawFile,
        table_name: &LakeTableName,
    ) -> Result<ImportedLakeTable, String>;
    async fn import_file(
        &self,
        workspace_id: Uuid,
        raw_file: &RawFile,
        requested_table_name: &LakeTableName,
    ) -> Result<Vec<ImportedLakeTable>, String>;
    async fn import_dbt_relation(
        &self,
        workspace_id: Uuid,
        import_path: &Path,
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
