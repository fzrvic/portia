use std::path::Path;
use uuid::Uuid;

use crate::application::ports::{lake::LakeCatalogManager, raw::RawFileRecord};
use crate::domain::environments::ProviderType;
use crate::infrastructure::duckdb::lake::{EnvironmentDatabase, LakeCatalog};

#[derive(Default, Clone)]
pub struct DuckDbLakeCatalogEngine;

impl DuckDbLakeCatalogEngine {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait::async_trait]
impl LakeCatalogManager for DuckDbLakeCatalogEngine {
    async fn drop_table(&self, workspace_id: Uuid, table_name: &str) -> Result<(), String> {
        let name = table_name.to_string();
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
        raw_file: &RawFileRecord,
        table_name: &str,
    ) -> Result<(String, i64, serde_json::Value, Option<String>), String> {
        let file = raw_file.clone();
        let name = table_name.to_string();
        let catalog = LakeCatalog::new(workspace_id);

        let imported = tokio::task::spawn_blocking(move || catalog.import_file(&file, &name))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

        imported
            .into_iter()
            .next()
            .map(|detail| detail.into_tuple())
            .ok_or_else(|| "Failed to generate lake table from parquet file".to_string())
    }

    async fn import_file(
        &self,
        workspace_id: Uuid,
        raw_file: &RawFileRecord,
        requested_table_name: &str,
    ) -> Result<Vec<(String, i64, serde_json::Value, Option<String>)>, String> {
        let file = raw_file.clone();
        let name = requested_table_name.to_string();
        let catalog = LakeCatalog::new(workspace_id);

        let imported = tokio::task::spawn_blocking(move || catalog.import_file(&file, &name))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

        Ok(imported.into_iter().map(|d| d.into_tuple()).collect())
    }

    async fn import_dbt_relation(
        &self,
        workspace_id: Uuid,
        import_path: &Path,
        relation_name: &str,
        lake_name: &str,
        run_id: Uuid,
    ) -> Result<crate::application::ports::lake::DbtRelationPromotionRecord, String> {
        let import_path = import_path.to_path_buf();
        let relation = relation_name.to_string();
        let lake_name = lake_name.to_string();
        let catalog = LakeCatalog::new(workspace_id);

        let promotion = tokio::task::spawn_blocking(move || {
            catalog.promote_dbt_relation(&import_path, &relation, &lake_name, run_id)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

        Ok(
            crate::application::ports::lake::DbtRelationPromotionRecord {
                row_count: promotion.row_count,
                schema_json: promotion.schema_json,
                backup_table_name: promotion.backup_table_name,
            },
        )
    }

    async fn rollback_dbt_promotion(
        &self,
        workspace_id: Uuid,
        lake_table_name: &str,
        backup_table_name: Option<&str>,
    ) -> Result<(), String> {
        let lake_name = lake_table_name.to_string();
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
