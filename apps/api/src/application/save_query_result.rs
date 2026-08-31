use std::sync::Arc;

use uuid::Uuid;

use crate::application::ports::{
    lake::{LakeCatalogManager, LakeRepository, LakeTableRecord},
    raw::{RawFileRecord, RawStorageManager},
};
use crate::domain::{
    lake::LakeTableName,
    query_execution::{ExecutionStatus, QueryPurpose},
};

#[derive(Clone)]
pub struct SaveQueryResultToLake {
    lake_repo: Arc<dyn LakeRepository>,
    catalog: Arc<dyn LakeCatalogManager>,
    raw_storage: Arc<dyn RawStorageManager>,
}

impl SaveQueryResultToLake {
    pub fn new(
        lake_repo: Arc<dyn LakeRepository>,
        catalog: Arc<dyn LakeCatalogManager>,
        raw_storage: Arc<dyn RawStorageManager>,
    ) -> Self {
        Self {
            lake_repo,
            catalog,
            raw_storage,
        }
    }

    pub async fn save(
        &self,
        workspace_id: Uuid,
        raw_name: String,
        execution_id: Uuid,
        provider_type: String,
        db_path: String,
    ) -> Result<LakeTableRecord, String> {
        let table_name = LakeTableName::new(&raw_name)?;
        if self
            .lake_repo
            .lake_table_name_exists(workspace_id, table_name.as_str())
            .await?
        {
            return Err(format!("Lake table '{table_name}' already exists"));
        }
        let (sql_query, status, purpose, environment_id) = self
            .lake_repo
            .get_completed_query_execution_info(workspace_id, execution_id)
            .await?
            .ok_or_else(|| "Completed query execution not found".to_string())?;
        if status.parse::<ExecutionStatus>().ok() != Some(ExecutionStatus::Completed)
            || purpose.parse::<QueryPurpose>().ok() != Some(QueryPurpose::Editor)
        {
            return Err("Only a completed editor query can be saved as a table".to_string());
        }
        if environment_id.is_none() {
            return Err("The completed query has no data environment".to_string());
        }

        let asset_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let parquet_filename = format!("{table_name}.parquet");
        crate::domain::raw_assets::safe_file_name(&parquet_filename)?;
        let parquet_path = self
            .raw_storage
            .asset_dir(asset_id)
            .join("files")
            .join(&parquet_filename);
        let parquet_path_string = parquet_path.to_string_lossy().to_string();

        if let Err(error) = self
            .catalog
            .export_query_to_parquet(
                &provider_type,
                &std::path::PathBuf::from(db_path),
                &sql_query,
                &parquet_path,
            )
            .await
        {
            self.remove_staging(asset_id).await;
            return Err(error);
        }
        let file_size = match tokio::fs::metadata(&parquet_path).await {
            Ok(metadata) => metadata.len() as i64,
            Err(error) => {
                self.remove_staging(asset_id).await;
                return Err(error.to_string());
            }
        };
        let raw_file = RawFileRecord {
            id: file_id,
            raw_asset_id: asset_id,
            relative_path: parquet_filename,
            format: "PARQUET".to_string(),
            size_bytes: file_size,
            created_at: chrono::Utc::now(),
        };
        let imported = match self
            .catalog
            .import_parquet_file(workspace_id, &raw_file, &table_name)
            .await
        {
            Ok(imported) => imported,
            Err(error) => {
                self.compensate(workspace_id, asset_id, &table_name).await;
                return Err(error);
            }
        };
        let imported_row_count = imported.row_count();
        let imported_schema = imported.schema_json();
        let table = match self
            .lake_repo
            .create_lake_table_from_query_parquet(
                workspace_id,
                asset_id,
                file_id,
                table_name.to_string(),
                parquet_path_string,
                execution_id,
                file_size,
                imported.source_relation,
                imported_row_count,
                imported_schema,
            )
            .await
        {
            Ok(table) => table,
            Err(error) => {
                self.compensate(workspace_id, asset_id, &table_name).await;
                return Err(error);
            }
        };
        if let Err(error) = self.raw_storage.upload_asset(asset_id).await {
            self.compensate(workspace_id, asset_id, &table_name).await;
            return Err(error);
        }
        self.remove_staging(asset_id).await;
        Ok(table)
    }

    async fn compensate(&self, workspace_id: Uuid, asset_id: Uuid, table_name: &LakeTableName) {
        let _ = self.catalog.drop_table(workspace_id, table_name).await;
        let _ = self
            .lake_repo
            .cleanup_query_table(workspace_id, asset_id, table_name.as_str())
            .await;
        self.remove_staging(asset_id).await;
    }

    async fn remove_staging(&self, asset_id: Uuid) {
        let _ = self.raw_storage.remove_asset_dir(asset_id).await;
    }
}
