use std::sync::Arc;
use uuid::Uuid;

use crate::{
    application::ports::{
        dataset::DatasetRepository,
        environment::EnvironmentRepository,
        lake::{
            LakeCatalogManager, LakeImportJobRecord, LakeJobRepository, LakeRepository,
            LakeWorkflowLauncher,
        },
        lake_change_outbox::LakeChangeOutboxRepository,
        query_execution::QueryExecutionRepository,
        raw::{RawRepository, RawStorageManager},
        task_dispatch::WorkflowDispatchOutboxRepository,
    },
    domain::lake::{LakeChangeEvent, LakeChangeType, LakeProducer, LakeProducerType, LakeTable},
};

#[derive(Clone)]
pub struct LakeApplicationService {
    lake_repo: Arc<dyn LakeRepository>,
    dataset_repo: Arc<dyn DatasetRepository>,
    lake_job_repo: Option<Arc<dyn LakeJobRepository>>,
    catalog_manager: Option<Arc<dyn LakeCatalogManager>>,
    workflow_launcher: Option<Arc<dyn LakeWorkflowLauncher>>,
    raw_repo: Option<Arc<dyn RawRepository>>,
    raw_storage: Option<Arc<dyn RawStorageManager>>,
    query_repo: Option<Arc<dyn QueryExecutionRepository>>,
    environment_repo: Option<Arc<dyn EnvironmentRepository>>,
    lake_change_outbox: Option<Arc<dyn LakeChangeOutboxRepository>>,
    workflow_dispatch_outbox: Option<Arc<dyn WorkflowDispatchOutboxRepository>>,
}

impl LakeApplicationService {
    pub fn new(
        lake_repo: Arc<dyn LakeRepository>,
        dataset_repo: Arc<dyn DatasetRepository>,
    ) -> Self {
        Self {
            lake_repo,
            dataset_repo,
            lake_job_repo: None,
            catalog_manager: None,
            workflow_launcher: None,
            raw_repo: None,
            raw_storage: None,
            query_repo: None,
            environment_repo: None,
            lake_change_outbox: None,
            workflow_dispatch_outbox: None,
        }
    }

    pub fn with_outbox(mut self, outbox: Arc<dyn LakeChangeOutboxRepository>) -> Self {
        self.lake_change_outbox = Some(outbox);
        self
    }

    pub fn with_workflow_outbox(
        mut self,
        outbox: Arc<dyn WorkflowDispatchOutboxRepository>,
    ) -> Self {
        self.workflow_dispatch_outbox = Some(outbox);
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_dependencies(
        lake_repo: Arc<dyn LakeRepository>,
        dataset_repo: Arc<dyn DatasetRepository>,
        lake_job_repo: Arc<dyn LakeJobRepository>,
        catalog_manager: Arc<dyn LakeCatalogManager>,
        workflow_launcher: Arc<dyn LakeWorkflowLauncher>,
        raw_repo: Arc<dyn RawRepository>,
        raw_storage: Arc<dyn RawStorageManager>,
        query_repo: Arc<dyn QueryExecutionRepository>,
        environment_repo: Arc<dyn EnvironmentRepository>,
        lake_change_outbox: Option<Arc<dyn LakeChangeOutboxRepository>>,
    ) -> Self {
        Self {
            lake_repo,
            dataset_repo,
            lake_job_repo: Some(lake_job_repo),
            catalog_manager: Some(catalog_manager),
            workflow_launcher: Some(workflow_launcher),
            raw_repo: Some(raw_repo),
            raw_storage: Some(raw_storage),
            query_repo: Some(query_repo),
            environment_repo: Some(environment_repo),
            lake_change_outbox,
            workflow_dispatch_outbox: None,
        }
    }

    pub async fn list_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTable>, String> {
        self.lake_repo.list_lake_tables(workspace_id).await
    }

    pub async fn find_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTable>, String> {
        self.lake_repo.find_lake_table(workspace_id, table_id).await
    }

    pub async fn ensure_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<LakeTable, String> {
        self.lake_repo
            .find_lake_table(workspace_id, table_id)
            .await?
            .ok_or_else(|| "Lake table not found".to_string())
    }

    pub async fn get_table_origin(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeProducer>, String> {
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
        let table = match self.deletion_guard(workspace_id, table_id).await? {
            Ok(table) => table,
            Err(error) => return Ok(Err(error)),
        };
        let res = self
            .lake_repo
            .delete_lake_table(workspace_id, table.id)
            .await?;
        if res.is_ok() {
            if let Some(outbox) = &self.lake_change_outbox {
                let _ = outbox
                    .record_event(&LakeChangeEvent::new(
                        workspace_id,
                        Some(table.id),
                        LakeChangeType::Deleted,
                        LakeProducerType::Dataset,
                        None,
                        None,
                        None,
                    ))
                    .await;
            }
        }
        Ok(res)
    }

    pub async fn delete_table_and_drop_catalog(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        let table = self
            .lake_repo
            .find_lake_table(workspace_id, table_id)
            .await?
            .ok_or_else(|| "Lake table not found".to_string())?;
        let dataset_names = self
            .dataset_repo
            .find_referencing_dataset_names(workspace_id, table_id)
            .await?;
        if !dataset_names.is_empty() {
            return Ok(Err(format!(
                "Cannot delete lake table '{}' because it is referenced by dataset(s): {}",
                table.name,
                dataset_names.join(", ")
            )));
        }
        let delete_res = self
            .lake_repo
            .delete_lake_table(workspace_id, table_id)
            .await?;
        if delete_res.is_ok() {
            if let Some(outbox) = &self.lake_change_outbox {
                let _ = outbox
                    .record_event(&LakeChangeEvent::new(
                        workspace_id,
                        Some(table_id),
                        LakeChangeType::Deleted,
                        LakeProducerType::Dataset,
                        None,
                        None,
                        None,
                    ))
                    .await;
            }
            if let Some(catalog) = &self.catalog_manager {
                catalog.drop_table(workspace_id, &table.name).await?;
            }
        }
        Ok(delete_res)
    }

    async fn deletion_guard(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<LakeTable, String>, String> {
        let table = match self
            .lake_repo
            .find_lake_table(workspace_id, table_id)
            .await?
        {
            Some(table) => table,
            None => return Ok(Err("Lake table not found".to_string())),
        };
        let dataset_names = self
            .dataset_repo
            .find_referencing_dataset_names(workspace_id, table_id)
            .await?;
        if dataset_names.is_empty() {
            Ok(Ok(table))
        } else {
            Ok(Err(format!(
                "Cannot delete lake table '{}' because it is referenced by dataset(s): {}",
                table.name,
                dataset_names.join(", ")
            )))
        }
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
            let default_name = std::path::Path::new(&file.original_file_name)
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
            .create_lake_import_job(
                job_id,
                workspace_id,
                workflow_id.clone(),
                raw_file_ids.clone(),
                table_names.clone(),
            )
            .await?;

        if let Some(outbox) = &self.workflow_dispatch_outbox {
            let command = crate::domain::tasks::LakeIngestionCommand::new(
                job_id,
                workspace_id,
                raw_file_ids,
                table_names,
            )?;
            let dispatch_envelope =
                crate::application::ports::task_dispatch::WorkflowDispatchEnvelope::from_command(
                    crate::application::durable_tasks::DurableTaskKind::LakeIngestion,
                    job_id,
                    workspace_id,
                    workflow_id,
                    &command,
                )?;
            if let Err(error) = outbox.enqueue(&dispatch_envelope).await {
                let _ = job_repo.fail_lake_import_job(job_id, &error).await;
                return Err(error);
            }
        }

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
    ) -> Result<LakeTable, String> {
        let catalog = self
            .catalog_manager
            .as_ref()
            .ok_or_else(|| "Catalog manager not configured".to_string())?;
        let storage = self
            .raw_storage
            .as_ref()
            .ok_or_else(|| "Raw storage not configured".to_string())?;
        let raw_repo = self
            .raw_repo
            .as_ref()
            .ok_or_else(|| "Raw repository not configured".to_string())?;
        let query_repo = self
            .query_repo
            .as_ref()
            .ok_or_else(|| "Query repository not configured".to_string())?;
        let environment_repo = self
            .environment_repo
            .as_ref()
            .ok_or_else(|| "Environment repository not configured".to_string())?;
        let mut save_service = crate::application::save_query_result::SaveQueryResultToLake::new(
            self.lake_repo.clone(),
            raw_repo.clone(),
            catalog.clone(),
            storage.clone(),
            query_repo.clone(),
            environment_repo.clone(),
        );
        if let Some(outbox) = &self.lake_change_outbox {
            save_service = save_service.with_outbox(outbox.clone());
        }
        save_service.save(workspace_id, raw_name, execution_id).await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_lake_table(
        &self,
        workspace_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        raw_file_id: Option<Uuid>,
        origin: LakeProducer,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, String> {
        let table = self
            .lake_repo
            .create_lake_table(
                workspace_id,
                name,
                source_table_name,
                raw_file_id,
                origin,
                row_count,
                schema_json,
            )
            .await?;
        if let Some(outbox) = &self.lake_change_outbox {
            let _ = outbox
                .record_event(&LakeChangeEvent::new(
                    workspace_id,
                    Some(table.id),
                    LakeChangeType::Created,
                    LakeProducerType::Query,
                    None,
                    None,
                    None,
                ))
                .await;
        }
        Ok(table)
    }

    pub async fn register_raw_file_table(
        &self,
        workspace_id: Uuid,
        raw_file_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, String> {
        let table = self
            .lake_repo
            .register_raw_file_table(
                workspace_id,
                raw_file_id,
                name,
                source_table_name,
                row_count,
                schema_json,
            )
            .await?;
        if let Some(outbox) = &self.lake_change_outbox {
            let _ = outbox
                .record_event(&LakeChangeEvent::new(
                    workspace_id,
                    Some(table.id),
                    LakeChangeType::Created,
                    LakeProducerType::RawFile,
                    Some(raw_file_id),
                    None,
                    None,
                ))
                .await;
        }
        Ok(table)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    use super::LakeApplicationService;
    use crate::{
        application::ports::{dataset::MockDatasetRepository, lake::LakeRepository},
        domain::{
            data_schema::RelationSchema,
            lake::{LakeProducer, LakeTable, LakeTableName, LakeTableStatus},
        },
    };

    #[derive(Default)]
    struct MockLakeRepository {
        tables: Mutex<Vec<LakeTable>>,
    }

    #[async_trait::async_trait]
    impl LakeRepository for MockLakeRepository {
        async fn is_raw_asset_referenced(
            &self,
            _workspace_id: Uuid,
            _asset_id: Uuid,
        ) -> Result<bool, String> {
            Ok(false)
        }

        async fn list_lake_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTable>, String> {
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
        ) -> Result<Option<LakeTable>, String> {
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
        ) -> Result<Option<LakeProducer>, String> {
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
                .any(|t| t.workspace_id == workspace_id && t.name.as_str() == name))
        }

        async fn create_lake_table(
            &self,
            workspace_id: Uuid,
            name: &str,
            _source_table_name: Option<&str>,
            _raw_file_id: Option<Uuid>,
            origin: LakeProducer,
            row_count: i64,
            schema_json: serde_json::Value,
        ) -> Result<LakeTable, String> {
            let tname = LakeTableName::new(name)?;
            let schema = RelationSchema::from_lake_schema(name, row_count, &schema_json)?;
            let table = LakeTable::new(
                Uuid::new_v4(),
                workspace_id,
                tname,
                schema,
                origin,
                row_count,
                LakeTableStatus::Active,
                chrono::Utc::now(),
            );
            self.tables.lock().unwrap().push(table.clone());
            Ok(table)
        }

        async fn register_raw_file_table(
            &self,
            workspace_id: Uuid,
            raw_file_id: Uuid,
            name: &str,
            _source_table_name: Option<&str>,
            row_count: i64,
            schema_json: serde_json::Value,
        ) -> Result<LakeTable, String> {
            let tname = LakeTableName::new(name)?;
            let schema = RelationSchema::from_lake_schema(name, row_count, &schema_json)?;
            let origin = LakeProducer::RawFile { raw_file_id };
            let table = LakeTable::new(
                Uuid::new_v4(),
                workspace_id,
                tname,
                schema,
                origin,
                row_count,
                LakeTableStatus::Active,
                chrono::Utc::now(),
            );
            self.tables.lock().unwrap().push(table.clone());
            Ok(table)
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
        ) -> Result<LakeTable, String> {
            Err("not implemented in mock".to_string())
        }
    }

    #[tokio::test]
    async fn lake_service_lists_finds_and_creates_tables() {
        let repo = Arc::new(MockLakeRepository::default());
        let mut datasets = MockDatasetRepository::new();
        datasets
            .expect_find_referencing_dataset_names()
            .returning(|_, _| Box::pin(async { Ok(vec![]) }));
        let service = LakeApplicationService::new(repo, Arc::new(datasets));
        let workspace_id = Uuid::new_v4();

        let origin = LakeProducer::QueryExport {
            execution_id: Uuid::new_v4(),
            source_table_name: Some("revenue".to_string()),
        };
        let table = service
            .create_lake_table(
                workspace_id,
                "monthly_revenue",
                Some("revenue"),
                None,
                origin,
                100,
                serde_json::json!([]),
            )
            .await
            .unwrap();

        assert_eq!(table.name.as_str(), "monthly_revenue");
        assert!(service
            .table_name_exists(workspace_id, "monthly_revenue")
            .await
            .unwrap());

        let found = service.find_table(workspace_id, table.id).await.unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().name.as_str(), "monthly_revenue");

        let deleted = service.delete_table(workspace_id, table.id).await.unwrap();
        assert!(deleted.is_ok());
        let after_delete = service.list_tables(workspace_id).await.unwrap();
        assert!(after_delete.is_empty());
    }

    #[tokio::test]
    async fn lake_service_blocks_deletion_when_a_dataset_references_the_table() {
        let repo = Arc::new(MockLakeRepository::default());
        let workspace_id = Uuid::new_v4();
        let table = repo
            .register_raw_file_table(
                workspace_id,
                Uuid::new_v4(),
                "orders_lake",
                None,
                10,
                serde_json::json!([]),
            )
            .await
            .unwrap();
        let mut datasets = MockDatasetRepository::new();
        datasets
            .expect_find_referencing_dataset_names()
            .returning(|_, _| Box::pin(async { Ok(vec!["monthly_orders".to_string()]) }));
        let service = LakeApplicationService::new(repo.clone(), Arc::new(datasets));

        let deletion = service.delete_table(workspace_id, table.id).await.unwrap();

        assert_eq!(
            deletion.unwrap_err(),
            "Cannot delete lake table 'orders_lake' because it is referenced by dataset(s): monthly_orders"
        );
        assert!(service
            .find_table(workspace_id, table.id)
            .await
            .unwrap()
            .is_some());
    }

    struct MockCatalogManager {
        dropped: Mutex<Vec<String>>,
    }

    #[async_trait::async_trait]
    impl crate::application::ports::lake::LakeCatalogManager for MockCatalogManager {
        async fn drop_table(
            &self,
            _workspace_id: Uuid,
            table_name: &crate::domain::lake::LakeTableName,
        ) -> Result<(), String> {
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
            _raw_file: &crate::domain::raw_assets::RawFile,
            _table_name: &crate::domain::lake::LakeTableName,
        ) -> Result<crate::domain::lake::ImportedLakeTable, String> {
            crate::domain::lake::ImportedLakeTable::new(
                crate::domain::lake::LakeTableName::new("query_table")?,
                10,
                vec![],
                None,
            )
        }

        async fn import_file(
            &self,
            _workspace_id: Uuid,
            _raw_file: &crate::domain::raw_assets::RawFile,
            _requested_table_name: &crate::domain::lake::LakeTableName,
        ) -> Result<Vec<crate::domain::lake::ImportedLakeTable>, String> {
            Ok(vec![crate::domain::lake::ImportedLakeTable::new(
                crate::domain::lake::LakeTableName::new("table")?,
                10,
                vec![],
                None,
            )?])
        }

        async fn import_dbt_relation(
            &self,
            _workspace_id: Uuid,
            _import_path: &std::path::Path,
            _relation_name: &str,
            _lake_name: &crate::domain::lake::LakeTableName,
            _run_id: Uuid,
        ) -> Result<crate::application::ports::lake::LakePromotionReceipt, String> {
            Ok(crate::application::ports::lake::LakePromotionReceipt::new(
                crate::domain::lake::ImportedLakeTable::new(
                    crate::domain::lake::LakeTableName::new("table")?,
                    10,
                    vec![],
                    None,
                )?,
                None,
            ))
        }

        async fn rollback_dbt_promotion(
            &self,
            _workspace_id: Uuid,
            _lake_table_name: &crate::domain::lake::LakeTableName,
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

        let mut datasets = MockDatasetRepository::new();
        datasets
            .expect_find_referencing_dataset_names()
            .returning(|_, _| Box::pin(async { Ok(vec![]) }));
        let service = LakeApplicationService {
            lake_repo: repo.clone(),
            dataset_repo: Arc::new(datasets),
            lake_job_repo: None,
            catalog_manager: Some(catalog.clone()),
            workflow_launcher: None,
            raw_repo: None,
            raw_storage: None,
            query_repo: None,
            environment_repo: None,
            lake_change_outbox: None,
            workflow_dispatch_outbox: None,
        };

        let del_res = service
            .delete_table_and_drop_catalog(workspace_id, table.id)
            .await
            .unwrap();
        assert!(del_res.is_ok());
        assert_eq!(catalog.dropped.lock().unwrap().as_slice(), &["users_lake"]);
    }
}
