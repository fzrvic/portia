use super::catalog::{LakeCatalogManager, LakePromotionReceipt};
use super::model::ImportedLakeTable;
use super::model::LakeTableName;
use crate::modules::environments::model::ProviderType;
use crate::modules::raw_assets::model::RawFile;
use crate::shared::sql_engine::lake::EnvironmentDatabase;
use crate::shared::sql_engine::lake::LakeCatalog;
use std::path::Path;
use uuid::Uuid;

#[derive(Default, Clone)]
pub struct DuckDbLakeCatalogEngine;

impl DuckDbLakeCatalogEngine {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait::async_trait]
impl LakeCatalogManager for DuckDbLakeCatalogEngine {
    async fn drop_table(
        &self,
        workspace_id: Uuid,
        table_name: &LakeTableName,
    ) -> Result<(), String> {
        let name = table_name.clone();
        let catalog = LakeCatalog::new(workspace_id);
        tokio::task::spawn_blocking(move || catalog.drop_table(&name))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }

    async fn export_query_to_parquet(
        &self,
        provider: &str,
        db_path: &Path,
        sql: &str,
        export_path: &Path,
    ) -> Result<(), String> {
        let provider_type = provider.parse::<ProviderType>()?;
        let db_path = db_path.to_path_buf();
        let sql = sql.to_string();
        let export_path = export_path.to_path_buf();

        tokio::task::spawn_blocking(move || {
            EnvironmentDatabase::export_path_query_to_parquet(
                provider_type,
                &db_path,
                &sql,
                &export_path,
            )
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
    }

    async fn import_parquet_file(
        &self,
        workspace_id: Uuid,
        raw_file: &RawFile,
        table_name: &LakeTableName,
    ) -> Result<ImportedLakeTable, String> {
        let file = raw_file.clone();
        let name = table_name.clone();
        let catalog = LakeCatalog::new(workspace_id);

        let imported = tokio::task::spawn_blocking(move || catalog.import_file(&file, &name))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

        imported
            .into_iter()
            .next()
            .ok_or_else(|| "Failed to generate lake table from parquet file".to_string())
    }

    async fn import_file(
        &self,
        workspace_id: Uuid,
        raw_file: &RawFile,
        requested_table_name: &LakeTableName,
    ) -> Result<Vec<ImportedLakeTable>, String> {
        let file = raw_file.clone();
        let name = requested_table_name.clone();
        let catalog = LakeCatalog::new(workspace_id);

        let imported = tokio::task::spawn_blocking(move || catalog.import_file(&file, &name))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

        Ok(imported)
    }

    async fn import_dbt_relation(
        &self,
        workspace_id: Uuid,
        import_path: &Path,
        relation_name: &str,
        lake_name: &LakeTableName,
        run_id: Uuid,
    ) -> Result<LakePromotionReceipt, String> {
        let import_path = import_path.to_path_buf();
        let relation = relation_name.to_string();
        let lake_name = lake_name.clone();
        let catalog = LakeCatalog::new(workspace_id);

        let promotion = tokio::task::spawn_blocking(move || {
            catalog.promote_dbt_relation(&import_path, &relation, &lake_name, run_id)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

        Ok(promotion)
    }

    async fn rollback_dbt_promotion(
        &self,
        workspace_id: Uuid,
        lake_table_name: &LakeTableName,
        backup_table_name: Option<&str>,
    ) -> Result<(), String> {
        let lake_name = lake_table_name.clone();
        let backup = backup_table_name.map(|s| s.to_string());
        let catalog = LakeCatalog::new(workspace_id);

        tokio::task::spawn_blocking(move || {
            catalog.rollback_dbt_promotion(&lake_name, backup.as_deref())
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
    }

    async fn finalize_dbt_promotion(
        &self,
        workspace_id: Uuid,
        backup_table_name: Option<&str>,
    ) -> Result<(), String> {
        let backup = backup_table_name.map(|s| s.to_string());
        let catalog = LakeCatalog::new(workspace_id);

        tokio::task::spawn_blocking(move || catalog.finalize_dbt_promotion(backup.as_deref()))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }
}
