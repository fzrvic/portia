use super::super::model::LakeProducer;
use super::super::model::LakeTable;
use uuid::Uuid;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeRepository: Send + Sync {
    async fn list_lake_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTable>, String>;
    async fn is_raw_asset_referenced(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<bool, String>;
    async fn find_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTable>, String>;
    async fn find_lake_table_origin(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeProducer>, String>;
    async fn lake_table_name_exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String>;
    #[allow(clippy::too_many_arguments)]
    async fn create_lake_table(
        &self,
        workspace_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        raw_file_id: Option<Uuid>,
        origin: LakeProducer,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, String>;
    async fn register_raw_file_table(
        &self,
        workspace_id: Uuid,
        raw_file_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, String>;
    async fn delete_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<(), String>, String>;
    async fn verify_lake_tables_exist(
        &self,
        workspace_id: Uuid,
        table_ids: &[Uuid],
    ) -> Result<bool, String>;
    #[allow(clippy::too_many_arguments)]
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
    ) -> Result<LakeTable, String>;
}
