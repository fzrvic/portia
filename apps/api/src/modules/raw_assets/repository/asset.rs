use super::super::model::RawAsset;
use super::super::model::RawFile;
use uuid::Uuid;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait RawRepository: Send + Sync {
    async fn has_source_key(&self, workspace_id: Uuid, source_key: &str) -> Result<bool, String>;
    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, String>;
    async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFile>, String>;
    async fn find_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAsset>, String>;
    async fn get_raw_files_by_ids(
        &self,
        workspace_id: Uuid,
        file_ids: &[Uuid],
    ) -> Result<Vec<RawFile>, String>;
    #[allow(clippy::too_many_arguments)]
    async fn create_raw_asset(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        source_type: &str,
        original_path: String,
        metadata: serde_json::Value,
        files: Vec<(String, String, i64)>,
    ) -> Result<RawAsset, String>;
    async fn delete_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String>;
}
