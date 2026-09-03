use std::sync::Arc;

use uuid::Uuid;

use crate::application::ports::{
    environment::EnvironmentRepository,
    lake::{LakeCatalogManager, LakeRepository},
    lake_change_outbox::LakeChangeOutboxRepository,
    query_execution::QueryExecutionRepository,
    raw::{RawRepository, RawStorageManager},
};
use crate::domain::{
    lake::{LakeChangeEvent, LakeChangeType, LakeProducer, LakeProducerType, LakeTable, LakeTableName},
    query_execution::{ExecutionStatus, QueryPurpose},
    raw_assets::RawFile,
};

#[derive(Clone)]
pub struct SaveQueryResultToLake {
    lake_repo: Arc<dyn LakeRepository>,
    raw_repo: Arc<dyn RawRepository>,
    catalog: Arc<dyn LakeCatalogManager>,
    raw_storage: Arc<dyn RawStorageManager>,
    query_repo: Arc<dyn QueryExecutionRepository>,
    environment_repo: Arc<dyn EnvironmentRepository>,
    lake_change_outbox: Option<Arc<dyn LakeChangeOutboxRepository>>,
}

impl SaveQueryResultToLake {
    pub fn new(
        lake_repo: Arc<dyn LakeRepository>,
        raw_repo: Arc<dyn RawRepository>,
        catalog: Arc<dyn LakeCatalogManager>,
        raw_storage: Arc<dyn RawStorageManager>,
        query_repo: Arc<dyn QueryExecutionRepository>,
        environment_repo: Arc<dyn EnvironmentRepository>,
    ) -> Self {
        Self {
            lake_repo,
            raw_repo,
            catalog,
            raw_storage,
            query_repo,
            environment_repo,
            lake_change_outbox: None,
        }
    }

    pub fn with_outbox(mut self, outbox: Arc<dyn LakeChangeOutboxRepository>) -> Self {
        self.lake_change_outbox = Some(outbox);
        self
    }

    pub async fn save(
        &self,
        workspace_id: Uuid,
        raw_name: String,
        execution_id: Uuid,
    ) -> Result<LakeTable, String> {
        let table_name = LakeTableName::new(&raw_name)?;
        if self
            .lake_repo
            .lake_table_name_exists(workspace_id, table_name.as_str())
            .await?
        {
            return Err(format!("Lake table '{table_name}' already exists"));
        }

        let execution = self
            .query_repo
            .get(workspace_id, execution_id)
            .await?
            .ok_or_else(|| "Completed query execution not found".to_string())?;

        if execution.status.parse::<ExecutionStatus>().ok() != Some(ExecutionStatus::Completed)
            || execution.purpose.parse::<QueryPurpose>().ok() != Some(QueryPurpose::Editor)
        {
            return Err("Only a completed editor query can be saved as a table".to_string());
        }

        let environment_id = execution
            .environment_id
            .ok_or_else(|| "The completed query has no data environment".to_string())?;

        let environment = self
            .environment_repo
            .find(workspace_id, environment_id)
            .await?
            .ok_or_else(|| "The query data environment no longer exists".to_string())?;

        let db_path = environment
            .config
            .get("db_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Environment database path is not configured".to_string())?
            .to_string();

        let provider_type = environment.provider_type.to_string();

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
                &execution.sql_text,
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

        let raw_file = RawFile::new(
            file_id,
            asset_id,
            &parquet_filename,
            &parquet_filename,
            file_size,
            None,
            chrono::Utc::now(),
        )?;

        let imported = match self
            .catalog
            .import_parquet_file(workspace_id, &raw_file, &table_name)
            .await
        {
            Ok(imported) => imported,
            Err(error) => {
                self.remove_staging(asset_id).await;
                return Err(error);
            }
        };

        let files = vec![(parquet_filename.clone(), "PARQUET".to_string(), file_size)];
        let metadata = serde_json::json!({ "execution_id": execution_id });
        if let Err(error) = self
            .raw_repo
            .create_raw_asset(
                asset_id,
                workspace_id,
                table_name.to_string(),
                Some("Created from a completed SQL query".to_string()),
                "QUERY",
                parquet_path_string,
                metadata,
                files,
            )
            .await
        {
            let _ = self.catalog.drop_table(workspace_id, &table_name).await;
            self.remove_staging(asset_id).await;
            return Err(error);
        }

        let origin = LakeProducer::QueryExport {
            execution_id,
            source_table_name: imported.source_relation.clone(),
        };
        let table = match self
            .lake_repo
            .create_lake_table(
                workspace_id,
                table_name.as_str(),
                imported.source_relation.as_deref(),
                Some(file_id),
                origin,
                imported.row_count(),
                imported.schema_json(),
            )
            .await
        {
            Ok(table) => table,
            Err(error) => {
                self.compensate(workspace_id, asset_id, None, &table_name).await;
                return Err(error);
            }
        };

        if let Err(error) = self.raw_storage.upload_asset(asset_id).await {
            self.compensate(workspace_id, asset_id, Some(table.id), &table_name).await;
            return Err(error);
        }

        self.remove_staging(asset_id).await;
        if let Some(outbox) = &self.lake_change_outbox {
            let _ = outbox
                .record_event(&LakeChangeEvent::new(
                    workspace_id,
                    Some(table.id),
                    LakeChangeType::Created,
                    LakeProducerType::Query,
                    Some(execution_id),
                    None,
                    None,
                ))
                .await;
        }
        Ok(table)
    }

    async fn compensate(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        table_id: Option<Uuid>,
        table_name: &LakeTableName,
    ) {
        let _ = self.catalog.drop_table(workspace_id, table_name).await;
        if let Some(tid) = table_id {
            let _ = self.lake_repo.delete_lake_table(workspace_id, tid).await;
        }
        let _ = self.raw_repo.delete_raw_asset(workspace_id, asset_id).await;
        self.remove_staging(asset_id).await;
    }

    async fn remove_staging(&self, asset_id: Uuid) {
        let _ = self.raw_storage.remove_asset_dir(asset_id).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::{
        environment::MockEnvironmentRepository,
        lake::{MockLakeCatalogManager, MockLakeRepository},
        query_execution::{MockQueryExecutionRepository, QueryExecution},
        raw::{MockRawRepository, MockRawStorageManager},
    };
    use crate::domain::{
        environments::{DataEnvironment, ProviderType},
        lake::{ImportedLakeTable, LakeTableStatus},
    };
    use chrono::Utc;

    #[tokio::test]
    async fn save_rejects_duplicate_table_name() {
        let mut lake_repo = MockLakeRepository::new();
        lake_repo
            .expect_lake_table_name_exists()
            .returning(|_, _| Box::pin(async { Ok(true) }));

        let raw_repo = MockRawRepository::new();
        let catalog = MockLakeCatalogManager::new();
        let raw_storage = MockRawStorageManager::new();
        let query_repo = MockQueryExecutionRepository::new();
        let env_repo = MockEnvironmentRepository::new();

        let service = SaveQueryResultToLake::new(
            Arc::new(lake_repo),
            Arc::new(raw_repo),
            Arc::new(catalog),
            Arc::new(raw_storage),
            Arc::new(query_repo),
            Arc::new(env_repo),
        );

        let err = service
            .save(Uuid::new_v4(), "existing_table".to_string(), Uuid::new_v4())
            .await
            .unwrap_err();
        assert!(err.contains("already exists"));
    }

    #[tokio::test]
    async fn save_rejects_missing_query_execution() {
        let mut lake_repo = MockLakeRepository::new();
        lake_repo
            .expect_lake_table_name_exists()
            .returning(|_, _| Box::pin(async { Ok(false) }));

        let raw_repo = MockRawRepository::new();
        let catalog = MockLakeCatalogManager::new();
        let raw_storage = MockRawStorageManager::new();
        let mut query_repo = MockQueryExecutionRepository::new();
        query_repo
            .expect_get()
            .returning(|_, _| Box::pin(async { Ok(None) }));

        let env_repo = MockEnvironmentRepository::new();

        let service = SaveQueryResultToLake::new(
            Arc::new(lake_repo),
            Arc::new(raw_repo),
            Arc::new(catalog),
            Arc::new(raw_storage),
            Arc::new(query_repo),
            Arc::new(env_repo),
        );

        let err = service
            .save(Uuid::new_v4(), "my_table".to_string(), Uuid::new_v4())
            .await
            .unwrap_err();
        assert!(err.contains("Completed query execution not found"));
    }

    #[tokio::test]
    async fn save_rejects_non_completed_query() {
        let mut lake_repo = MockLakeRepository::new();
        lake_repo
            .expect_lake_table_name_exists()
            .returning(|_, _| Box::pin(async { Ok(false) }));

        let raw_repo = MockRawRepository::new();
        let catalog = MockLakeCatalogManager::new();
        let raw_storage = MockRawStorageManager::new();
        let mut query_repo = MockQueryExecutionRepository::new();
        let exec_id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let exec = QueryExecution::new(
            exec_id,
            workspace_id,
            Some(Uuid::new_v4()),
            None,
            "SELECT 1",
            "EDITOR",
            "RUNNING",
            None,
            None,
            None,
            false,
            Utc::now(),
            None,
            None,
        )
        .unwrap();
        let exec_clone = exec.clone();
        query_repo
            .expect_get()
            .returning(move |_, _| {
                let val = exec_clone.clone();
                Box::pin(async move { Ok(Some(val)) })
            });

        let env_repo = MockEnvironmentRepository::new();

        let service = SaveQueryResultToLake::new(
            Arc::new(lake_repo),
            Arc::new(raw_repo),
            Arc::new(catalog),
            Arc::new(raw_storage),
            Arc::new(query_repo),
            Arc::new(env_repo),
        );

        let err = service
            .save(workspace_id, "my_table".to_string(), exec_id)
            .await
            .unwrap_err();
        assert!(err.contains("Only a completed editor query"));
    }

    #[tokio::test]
    async fn save_successful_query_export_coordinates_services() {
        let workspace_id = Uuid::new_v4();
        let exec_id = Uuid::new_v4();
        let env_id = Uuid::new_v4();

        let mut lake_repo = MockLakeRepository::new();
        lake_repo
            .expect_lake_table_name_exists()
            .returning(|_, _| Box::pin(async { Ok(false) }));
        lake_repo
            .expect_create_lake_table()
            .returning(move |ws, name, src, _rf, origin, row_count, schema| {
                let tname = LakeTableName::new(name).unwrap();
                let rschema =
                    crate::domain::data_schema::RelationSchema::from_lake_schema(name, row_count, &schema).unwrap();
                let _ = src;
                Box::pin(async move {
                    Ok(LakeTable::new(
                        Uuid::new_v4(),
                        ws,
                        tname,
                        rschema,
                        origin,
                        row_count,
                        LakeTableStatus::Active,
                        Utc::now(),
                    ))
                })
            });

        let mut raw_repo = MockRawRepository::new();
        raw_repo
            .expect_create_raw_asset()
            .returning(|id, ws, name, desc, st, op, meta, files| {
                let asset_name = crate::domain::raw_assets::RawAssetName::new(&name).unwrap();
                let rfiles = files
                    .into_iter()
                    .map(|(p, _, s)| {
                        RawFile::new(Uuid::new_v4(), id, &p, &p, s, None, Utc::now()).unwrap()
                    })
                    .collect();
                let _ = (desc, st, meta);
                Box::pin(async move {
                    crate::domain::raw_assets::RawAsset::new(
                        id,
                        ws,
                        asset_name,
                        &op,
                        0,
                        crate::domain::raw_assets::RawAssetFormat::Parquet,
                        crate::domain::raw_assets::ImportProvider::DirectUpload { file_name: name },
                        rfiles,
                        Utc::now(),
                    )
                })
            });

        let temp_dir = std::env::temp_dir().join(format!("test_save_query_{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(&temp_dir).await.unwrap();
        let temp_path = temp_dir.clone();

        let mut catalog = MockLakeCatalogManager::new();
        catalog
            .expect_export_query_to_parquet()
            .returning(|_, _, _, path| {
                let p = path.to_path_buf();
                Box::pin(async move {
                    if let Some(parent) = p.parent() {
                        tokio::fs::create_dir_all(parent).await.unwrap();
                    }
                    tokio::fs::write(&p, b"mock parquet").await.unwrap();
                    Ok(())
                })
            });
        catalog
            .expect_import_parquet_file()
            .returning(|_, _, name| {
                let tname = name.clone();
                Box::pin(async move {
                    ImportedLakeTable::new(tname, 1, vec![], None)
                })
            });

        let mut raw_storage = MockRawStorageManager::new();
        let temp_dir_clone = temp_path.clone();
        raw_storage
            .expect_asset_dir()
            .returning(move |id| temp_dir_clone.join(id.to_string()));
        raw_storage
            .expect_upload_asset()
            .returning(|_| Box::pin(async { Ok(()) }));
        raw_storage
            .expect_remove_asset_dir()
            .returning(|_| Box::pin(async { Ok(()) }));

        let mut query_repo = MockQueryExecutionRepository::new();
        let exec = QueryExecution::new(
            exec_id,
            workspace_id,
            Some(env_id),
            None,
            "SELECT 42 as result",
            "EDITOR",
            "COMPLETED",
            None,
            None,
            None,
            false,
            Utc::now(),
            None,
            None,
        )
        .unwrap();
        let exec_clone2 = exec.clone();
        query_repo
            .expect_get()
            .returning(move |_, _| {
                let val = exec_clone2.clone();
                Box::pin(async move { Ok(Some(val)) })
            });

        let mut env_repo = MockEnvironmentRepository::new();
        let env = DataEnvironment {
            id: env_id,
            workspace_id,
            name: "Default Env".to_string(),
            provider_type: ProviderType::DuckDb,
            engine_type: "DUCKDB_FILE".to_string(),
            storage_type: "BACKEND_FILE".to_string(),
            config: serde_json::json!({ "db_path": "/tmp/duckdb.db" }),
            created_at: Utc::now(),
        };
        let env_clone = env.clone();
        env_repo
            .expect_find()
            .returning(move |_, _| {
                let val = env_clone.clone();
                Box::pin(async move { Ok(Some(val)) })
            });

        let service = SaveQueryResultToLake::new(
            Arc::new(lake_repo),
            Arc::new(raw_repo),
            Arc::new(catalog),
            Arc::new(raw_storage),
            Arc::new(query_repo),
            Arc::new(env_repo),
        );

        let table = service
            .save(workspace_id, "query_table".to_string(), exec_id)
            .await
            .unwrap();

        assert_eq!(table.name.as_str(), "query_table");
    }
}
