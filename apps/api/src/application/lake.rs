use std::sync::Arc;
use uuid::Uuid;

use crate::application::ports::lake::{LakeRepository, LakeTableOriginRecord, LakeTableRecord};

#[derive(Clone)]
pub struct LakeApplicationService {
    lake_repo: Arc<dyn LakeRepository>,
}

impl LakeApplicationService {
    pub fn new(lake_repo: Arc<dyn LakeRepository>) -> Self {
        Self { lake_repo }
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
}
