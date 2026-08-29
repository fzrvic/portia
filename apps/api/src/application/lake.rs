use std::sync::Arc;
use uuid::Uuid;

use crate::application::ports::{
    lake::{
        LakeCatalogManager, LakeImportJobRecord, LakeJobRepository, LakeRepository,
        LakeTableOriginRecord, LakeTableRecord, LakeWorkflowLauncher,
    },
    raw::{RawRepository, RawStorageManager},
};

#[derive(Clone)]
pub struct LakeApplicationService {
    lake_repo: Arc<dyn LakeRepository>,
    lake_job_repo: Option<Arc<dyn LakeJobRepository>>,
    catalog_manager: Option<Arc<dyn LakeCatalogManager>>,
    workflow_launcher: Option<Arc<dyn LakeWorkflowLauncher>>,
    raw_repo: Option<Arc<dyn RawRepository>>,
    raw_storage: Option<Arc<dyn RawStorageManager>>,
}

impl LakeApplicationService {
    pub fn new(lake_repo: Arc<dyn LakeRepository>) -> Self {
        Self {
            lake_repo,
            lake_job_repo: None,
            catalog_manager: None,
            workflow_launcher: None,
            raw_repo: None,
            raw_storage: None,
        }
    }

    pub fn with_dependencies(
        lake_repo: Arc<dyn LakeRepository>,
        lake_job_repo: Arc<dyn LakeJobRepository>,
        catalog_manager: Arc<dyn LakeCatalogManager>,
        workflow_launcher: Arc<dyn LakeWorkflowLauncher>,
        raw_repo: Arc<dyn RawRepository>,
        raw_storage: Arc<dyn RawStorageManager>,
    ) -> Self {
        Self {
            lake_repo,
            lake_job_repo: Some(lake_job_repo),
            catalog_manager: Some(catalog_manager),
            workflow_launcher: Some(workflow_launcher),
            raw_repo: Some(raw_repo),
            raw_storage: Some(raw_storage),
        }
    }

    pub async fn list_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTableRecord>, String> {
        self.lake_repo.list_lake_tables(workspace_id).await
    }

    pub async fn find_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTableRecord>, String> {
        self.lake_repo.find_lake_table(workspace_id, table_id).await
    }

    pub async fn ensure_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<LakeTableRecord, String> {
        self.lake_repo
            .find_lake_table(workspace_id, table_id)
            .await?
            .ok_or_else(|| "Lake table not found".to_string())
    }

    pub async fn get_table_origin(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTableOriginRecord>, String> {
        self.lake_repo
            .find_lake_table_origin(workspace_id, table_id)
            .await
    }

    pub async fn table_name_exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String> {
        self.lake_repo
            .lake_table_name_exists(workspace_id, name)
            .await
    }

    pub async fn delete_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        self.lake_repo
            .delete_lake_table(workspace_id, table_id)
            .await
    }

    pub async fn delete_table_and_drop_catalog(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        let table = match self
            .lake_repo
            .find_lake_table(workspace_id, table_id)
            .await?
        {
            Some(table) => table,
            None => return Err("Lake table not found".to_string()),
        };
        let delete_res = self
            .lake_repo
            .delete_lake_table(workspace_id, table_id)
            .await?;
        if delete_res.is_ok() {
            if let Some(catalog) = &self.catalog_manager {
                catalog.drop_table(workspace_id, &table.name).await?;
            }
        }
        Ok(delete_res)
    }

    pub async fn start_lake_import(
        &self,
        workspace_id: Uuid,
        raw_file_ids: Vec<Uuid>,
        table_names_override: std::collections::HashMap<Uuid, String>,
    ) -> Result<LakeImportJobRecord, String> {
        if raw_file_ids.is_empty() {
            return Err("Select at least one raw file".to_string());
        }
        let raw_repo = self
            .raw_repo
            .as_ref()
            .ok_or_else(|| "Raw repository not configured".to_string())?;
        let job_repo = self
            .lake_job_repo
            .as_ref()
            .ok_or_else(|| "Lake job repository not configured".to_string())?;
        let launcher = self
            .workflow_launcher
            .as_ref()
            .ok_or_else(|| "Lake workflow launcher not configured".to_string())?;

        let files = raw_repo
            .get_raw_files_by_ids(workspace_id, &raw_file_ids)
            .await?;

        if files.len() != raw_file_ids.len() {
            return Err("A selected raw file was not found".to_string());
        }

        let mut table_names = std::collections::HashMap::new();
        for file in files {
            let default_name = std::path::Path::new(&file.relative_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("table")
                .to_string();
            let requested_name = table_names_override
                .get(&file.id)
                .cloned()
                .unwrap_or(default_name);
            let valid = crate::domain::datasets::validate_name(&requested_name)?;
            table_names.insert(file.id, valid);
        }

        let job_id = Uuid::new_v4();
        let workflow_id = format!("lake-import-{job_id}");

        let job = job_repo
            .create_lake_import_job(job_id, workspace_id, workflow_id, raw_file_ids, table_names)
            .await?;

        if let Err(error) = launcher.start_ingestion(workspace_id, job_id).await {
            let _ = job_repo.fail_lake_import_job(job_id, &error).await;
            return Err(format!("Unable to start lake import: {error}"));
        }

        Ok(job)
    }

    pub async fn create_lake_table_from_query(
        &self,
        workspace_id: Uuid,
        raw_name: String,
        execution_id: Uuid,
        provider_type: String,
        db_path: String,
    ) -> Result<LakeTableRecord, String> {
        let table_name = crate::domain::datasets::validate_name(&raw_name)?;
        let name_exists = self
            .lake_repo
            .lake_table_name_exists(workspace_id, &table_name)
            .await?;
        if name_exists {
            return Err(format!("Lake table '{table_name}' already exists"));
        }

        let execution = self
            .lake_repo
            .get_completed_query_execution_info(workspace_id, execution_id)
            .await?;
        let (sql_query, status, purpose, environment_id) =
            execution.ok_or_else(|| "Completed query execution not found".to_string())?;
        let execution_status = status
            .parse::<crate::domain::query_execution::ExecutionStatus>()
            .ok();
        let query_purpose = purpose
            .parse::<crate::domain::query_execution::QueryPurpose>()
            .ok();
        if execution_status != Some(crate::domain::query_execution::ExecutionStatus::Completed)
            || query_purpose != Some(crate::domain::query_execution::QueryPurpose::Editor)
        {
            return Err("Only a completed editor query can be saved as a table".to_string());
        }
        if environment_id.is_none() {
            return Err("The completed query has no data environment".to_string());
        }

        let raw_storage = self
            .raw_storage
            .as_ref()
            .ok_or_else(|| "Raw storage not configured".to_string())?;
        let catalog_manager = self
            .catalog_manager
            .as_ref()
            .ok_or_else(|| "Catalog manager not configured".to_string())?;

        let asset_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let raw_dir = raw_storage.asset_dir(asset_id);
        let parquet_filename = format!("{table_name}.parquet");
        crate::domain::raw_assets::safe_file_name(&parquet_filename)?;

        let export_db_path = std::path::PathBuf::from(db_path);
        let parquet_path = raw_dir.join("files").join(&parquet_filename);
        let parquet_path_str = parquet_path.to_string_lossy().to_string();

        if let Err(error) = catalog_manager
            .export_query_to_parquet(&provider_type, &export_db_path, &sql_query, &parquet_path)
            .await
        {
            let _ = raw_storage.remove_asset_dir(asset_id).await;
            return Err(error);
        }

        let metadata = match tokio::fs::metadata(&parquet_path).await {
            Ok(m) => m,
            Err(e) => {
                let _ = raw_storage.remove_asset_dir(asset_id).await;
                return Err(e.to_string());
            }
        };
        let file_size = metadata.len() as i64;

        let raw_file = crate::application::ports::raw::RawFileRecord {
            id: file_id,
            raw_asset_id: asset_id,
            relative_path: parquet_filename,
            format: "PARQUET".to_string(),
            size_bytes: file_size,
            created_at: chrono::Utc::now(),
        };

        let (_name, row_count, schema_json, source_table_name) = match catalog_manager
            .import_parquet_file(workspace_id, &raw_file, &table_name)
            .await
        {
            Ok(info) => info,
            Err(e) => {
                let _ = catalog_manager.drop_table(workspace_id, &table_name).await;
                let _ = self
                    .lake_repo
                    .cleanup_query_table(workspace_id, asset_id, &table_name)
                    .await;
                let _ = raw_storage.remove_asset_dir(asset_id).await;
                return Err(e);
            }
        };

        let lake_table = match self
            .lake_repo
            .create_lake_table_from_query_parquet(
                workspace_id,
                asset_id,
                file_id,
                table_name.clone(),
                parquet_path_str,
                execution_id,
                file_size,
                source_table_name,
                row_count,
                schema_json,
            )
            .await
        {
            Ok(table) => table,
            Err(e) => {
                let _ = catalog_manager.drop_table(workspace_id, &table_name).await;
                let _ = self
                    .lake_repo
                    .cleanup_query_table(workspace_id, asset_id, &table_name)
                    .await;
                let _ = raw_storage.remove_asset_dir(asset_id).await;
                return Err(e);
            }
        };

        if let Err(e) = raw_storage.upload_asset(asset_id).await {
            let _ = catalog_manager.drop_table(workspace_id, &table_name).await;
            let _ = self
                .lake_repo
                .cleanup_query_table(workspace_id, asset_id, &table_name)
                .await;
            let _ = raw_storage.remove_asset_dir(asset_id).await;
            return Err(e);
        }

        let _ = raw_storage.remove_asset_dir(asset_id).await;
        Ok(lake_table)
    }

    pub async fn cleanup_query_table(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        table_name: &str,
    ) -> Result<(), String> {
        self.lake_repo
            .cleanup_query_table(workspace_id, asset_id, table_name)
            .await
    }

    pub async fn get_completed_query_info(
        &self,
        workspace_id: Uuid,
        execution_id: Uuid,
    ) -> Result<Option<(String, String, String, Option<Uuid>)>, String> {
        self.lake_repo
            .get_completed_query_execution_info(workspace_id, execution_id)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_table_from_query_parquet(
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
    ) -> Result<LakeTableRecord, String> {
        self.lake_repo
            .create_lake_table_from_query_parquet(
                workspace_id,
                asset_id,
                file_id,
                table_name,
                parquet_path_str,
                execution_id,
                file_size,
                source_table_name,
                row_count,
                schema_json,
            )
            .await
    }

    pub async fn register_raw_file_table(
        &self,
        workspace_id: Uuid,
        raw_file_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTableRecord, String> {
        self.lake_repo
            .register_raw_file_table(
                workspace_id,
                raw_file_id,
                name,
                source_table_name,
                row_count,
                schema_json,
            )
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    use super::LakeApplicationService;
    use crate::application::ports::lake::{LakeRepository, LakeTableOriginRecord, LakeTableRecord};

    #[derive(Default)]
    struct MockLakeRepository {
        tables: Mutex<Vec<LakeTableRecord>>,
    }

    #[async_trait::async_trait]
    impl LakeRepository for MockLakeRepository {
        async fn list_lake_tables(
            &self,
            workspace_id: Uuid,
        ) -> Result<Vec<LakeTableRecord>, String> {
            Ok(self
                .tables
                .lock()
                .unwrap()
                .iter()
                .filter(|t| t.workspace_id == workspace_id)
                .cloned()
                .collect())
        }

        async fn find_lake_table(
            &self,
            workspace_id: Uuid,
            table_id: Uuid,
        ) -> Result<Option<LakeTableRecord>, String> {
            Ok(self
                .tables
                .lock()
                .unwrap()
                .iter()
                .find(|t| t.workspace_id == workspace_id && t.id == table_id)
                .cloned())
        }

        async fn find_lake_table_origin(
            &self,
            _workspace_id: Uuid,
            _table_id: Uuid,
        ) -> Result<Option<LakeTableOriginRecord>, String> {
            Ok(None)
        }

        async fn lake_table_name_exists(
            &self,
            workspace_id: Uuid,
            name: &str,
        ) -> Result<bool, String> {
            Ok(self
                .tables
                .lock()
                .unwrap()
                .iter()
                .any(|t| t.workspace_id == workspace_id && t.name == name))
        }

        async fn create_lake_table_from_query_parquet(
            &self,
            workspace_id: Uuid,
            _asset_id: Uuid,
            file_id: Uuid,
            table_name: String,
            _parquet_path_str: String,
            _execution_id: Uuid,
            _file_size: i64,
            source_table_name: Option<String>,
            row_count: i64,
            schema_json: serde_json::Value,
        ) -> Result<LakeTableRecord, String> {
            let table = LakeTableRecord {
                id: Uuid::new_v4(),
                workspace_id,
                raw_file_id: Some(file_id),
                source_table_name,
                name: table_name,
                row_count,
                schema_json,
                status: "ACTIVE".to_string(),
                created_at: chrono::Utc::now(),
            };
            self.tables.lock().unwrap().push(table.clone());
            Ok(table)
        }

        async fn register_raw_file_table(
            &self,
            workspace_id: Uuid,
            raw_file_id: Uuid,
            name: &str,
            source_table_name: Option<&str>,
            row_count: i64,
            schema_json: serde_json::Value,
        ) -> Result<LakeTableRecord, String> {
            let table = LakeTableRecord {
                id: Uuid::new_v4(),
                workspace_id,
                raw_file_id: Some(raw_file_id),
                source_table_name: source_table_name.map(String::from),
                name: name.to_string(),
                row_count,
                schema_json,
                status: "ACTIVE".to_string(),
                created_at: chrono::Utc::now(),
            };
            self.tables.lock().unwrap().push(table.clone());
            Ok(table)
        }

        async fn cleanup_query_table(
            &self,
            _workspace_id: Uuid,
            _asset_id: Uuid,
            _table_name: &str,
        ) -> Result<(), String> {
            Ok(())
        }

        async fn delete_lake_table(
            &self,
            workspace_id: Uuid,
            table_id: Uuid,
        ) -> Result<Result<(), String>, String> {
            self.tables
                .lock()
                .unwrap()
                .retain(|t| !(t.workspace_id == workspace_id && t.id == table_id));
            Ok(Ok(()))
        }

        async fn get_completed_query_execution_info(
            &self,
            _workspace_id: Uuid,
            _execution_id: Uuid,
        ) -> Result<Option<(String, String, String, Option<Uuid>)>, String> {
            Ok(None)
        }

        async fn verify_lake_tables_exist(
            &self,
            _workspace_id: Uuid,
            _table_ids: &[Uuid],
        ) -> Result<bool, String> {
            Ok(true)
        }

        async fn register_dbt_materialization(
            &self,
            _workspace_id: Uuid,
            _model_id: Uuid,
            _revision_id: Uuid,
            _run_id: Uuid,
            _name: &str,
            _source_relation: &str,
            _row_count: i64,
            _schema_json: serde_json::Value,
        ) -> Result<LakeTableRecord, String> {
            Err("not implemented in mock".to_string())
        }
    }

    #[tokio::test]
    async fn lake_service_lists_finds_and_creates_tables() {
        let repo = Arc::new(MockLakeRepository::default());
        let service = LakeApplicationService::new(repo);
        let workspace_id = Uuid::new_v4();

        let table = service
            .create_table_from_query_parquet(
                workspace_id,
                Uuid::new_v4(),
                Uuid::new_v4(),
                "monthly_revenue".to_string(),
                "/tmp/rev.parquet".to_string(),
                Uuid::new_v4(),
                2048,
                Some("revenue".to_string()),
                100,
                serde_json::json!([]),
            )
            .await
            .unwrap();

        assert_eq!(table.name, "monthly_revenue");
        assert!(service
            .table_name_exists(workspace_id, "monthly_revenue")
            .await
            .unwrap());

        let found = service.find_table(workspace_id, table.id).await.unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, "monthly_revenue");

        let deleted = service.delete_table(workspace_id, table.id).await.unwrap();
        assert!(deleted.is_ok());
        let after_delete = service.list_tables(workspace_id).await.unwrap();
        assert!(after_delete.is_empty());
    }

    struct MockCatalogManager {
        dropped: Mutex<Vec<String>>,
    }

    #[async_trait::async_trait]
    impl crate::application::ports::lake::LakeCatalogManager for MockCatalogManager {
        async fn drop_table(&self, _workspace_id: Uuid, table_name: &str) -> Result<(), String> {
            self.dropped.lock().unwrap().push(table_name.to_string());
            Ok(())
        }

        async fn export_query_to_parquet(
            &self,
            _provider: &str,
            _db_path: &std::path::Path,
            _sql: &str,
            _export_path: &std::path::Path,
        ) -> Result<(), String> {
            Ok(())
        }

        async fn import_parquet_file(
            &self,
            _workspace_id: Uuid,
            _raw_file: &crate::application::ports::raw::RawFileRecord,
            _table_name: &str,
        ) -> Result<(String, i64, serde_json::Value, Option<String>), String> {
            Ok(("query_table".to_string(), 10, serde_json::json!([]), None))
        }

        async fn import_file(
            &self,
            _workspace_id: Uuid,
            _raw_file: &crate::application::ports::raw::RawFileRecord,
            _requested_table_name: &str,
        ) -> Result<Vec<(String, i64, serde_json::Value, Option<String>)>, String> {
            Ok(vec![("table".to_string(), 10, serde_json::json!([]), None)])
        }

        async fn import_dbt_relation(
            &self,
            _workspace_id: Uuid,
            _import_path: &std::path::Path,
            _relation_name: &str,
            _lake_name: &str,
            _run_id: Uuid,
        ) -> Result<crate::application::ports::lake::DbtRelationPromotionRecord, String> {
            Ok(
                crate::application::ports::lake::DbtRelationPromotionRecord {
                    row_count: 10,
                    schema_json: serde_json::json!([]),
                    backup_table_name: None,
                },
            )
        }

        async fn rollback_dbt_promotion(
            &self,
            _workspace_id: Uuid,
            _lake_table_name: &str,
            _backup_table_name: Option<&str>,
        ) -> Result<(), String> {
            Ok(())
        }

        async fn finalize_dbt_promotion(
            &self,
            _workspace_id: Uuid,
            _backup_table_name: Option<&str>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn lake_service_deletes_table_and_drops_catalog() {
        let repo = Arc::new(MockLakeRepository::default());
        let catalog = Arc::new(MockCatalogManager {
            dropped: Mutex::new(Vec::new()),
        });
        let workspace_id = Uuid::new_v4();

        let table = repo
            .register_raw_file_table(
                workspace_id,
                Uuid::new_v4(),
                "users_lake",
                None,
                50,
                serde_json::json!([]),
            )
            .await
            .unwrap();

        let service = LakeApplicationService {
            lake_repo: repo.clone(),
            lake_job_repo: None,
            catalog_manager: Some(catalog.clone()),
            workflow_launcher: None,
            raw_repo: None,
            raw_storage: None,
        };

        let del_res = service
            .delete_table_and_drop_catalog(workspace_id, table.id)
            .await
            .unwrap();
        assert!(del_res.is_ok());
        assert_eq!(catalog.dropped.lock().unwrap().as_slice(), &["users_lake"]);
    }
}
