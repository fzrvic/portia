use std::sync::Arc;
use uuid::Uuid;

use crate::application::ports::raw::{RawAssetRecord, RawFileRecord, RawRepository};

#[derive(Clone)]
pub struct RawAssetApplicationService {
    raw_repo: Arc<dyn RawRepository>,
}

impl RawAssetApplicationService {
    pub fn new(raw_repo: Arc<dyn RawRepository>) -> Self {
        Self { raw_repo }
    }

    pub async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAssetRecord>, String> {
        self.raw_repo.list_assets(workspace_id).await
    }

    pub async fn list_files(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Vec<RawFileRecord>, String> {
        self.ensure_asset(workspace_id, asset_id).await?;
        self.raw_repo.list_files(asset_id).await
    }

    pub async fn find_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAssetRecord>, String> {
        self.raw_repo.find_raw_asset(workspace_id, asset_id).await
    }

    pub async fn ensure_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<RawAssetRecord, String> {
        self.raw_repo
            .find_raw_asset(workspace_id, asset_id)
            .await?
            .ok_or_else(|| "Raw asset not found".to_string())
    }

    pub async fn create_raw_asset(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        source_type: &str,
        original_path: String,
        metadata: serde_json::Value,
        files: Vec<(String, String, i64)>,
    ) -> Result<RawAssetRecord, String> {
        self.raw_repo
            .create_raw_asset(
                id,
                workspace_id,
                name,
                description,
                source_type,
                original_path,
                metadata,
                files,
            )
            .await
    }

    pub async fn delete_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        self.ensure_asset(workspace_id, asset_id).await?;
        self.raw_repo.delete_raw_asset(workspace_id, asset_id).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    use super::RawAssetApplicationService;
    use crate::application::ports::raw::{RawAssetRecord, RawFileRecord, RawRepository};

    #[derive(Default)]
    struct MockRawRepository {
        assets: Mutex<Vec<RawAssetRecord>>,
        files: Mutex<Vec<RawFileRecord>>,
    }

    #[async_trait::async_trait]
    impl RawRepository for MockRawRepository {
        async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAssetRecord>, String> {
            Ok(self
                .assets
                .lock()
                .unwrap()
                .iter()
                .filter(|a| a.workspace_id == workspace_id)
                .cloned()
                .collect())
        }

        async fn find_raw_asset(
            &self,
            workspace_id: Uuid,
            asset_id: Uuid,
        ) -> Result<Option<RawAssetRecord>, String> {
            Ok(self
                .assets
                .lock()
                .unwrap()
                .iter()
                .find(|a| a.workspace_id == workspace_id && a.id == asset_id)
                .cloned())
        }

        async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFileRecord>, String> {
            Ok(self
                .files
                .lock()
                .unwrap()
                .iter()
                .filter(|f| f.raw_asset_id == asset_id)
                .cloned()
                .collect())
        }

        async fn get_raw_files_by_ids(
            &self,
            _workspace_id: Uuid,
            file_ids: &[Uuid],
        ) -> Result<Vec<RawFileRecord>, String> {
            Ok(self
                .files
                .lock()
                .unwrap()
                .iter()
                .filter(|f| file_ids.contains(&f.id))
                .cloned()
                .collect())
        }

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
        ) -> Result<RawAssetRecord, String> {
            let asset = RawAssetRecord {
                id,
                workspace_id,
                name,
                description,
                source_type: source_type.to_string(),
                original_path,
                metadata,
                created_at: chrono::Utc::now(),
            };
            self.assets.lock().unwrap().push(asset.clone());
            for (relative_path, format, size_bytes) in files {
                self.files.lock().unwrap().push(RawFileRecord {
                    id: Uuid::new_v4(),
                    raw_asset_id: id,
                    relative_path,
                    format,
                    size_bytes,
                    created_at: chrono::Utc::now(),
                });
            }
            Ok(asset)
        }

        async fn delete_raw_asset(
            &self,
            workspace_id: Uuid,
            asset_id: Uuid,
        ) -> Result<Result<(), String>, String> {
            self.assets
                .lock()
                .unwrap()
                .retain(|a| !(a.workspace_id == workspace_id && a.id == asset_id));
            self.files
                .lock()
                .unwrap()
                .retain(|f| f.raw_asset_id != asset_id);
            Ok(Ok(()))
        }
    }

    #[tokio::test]
    async fn raw_asset_service_lists_and_ensures_assets() {
        let repo = Arc::new(MockRawRepository::default());
        let service = RawAssetApplicationService::new(repo.clone());
        let workspace_id = Uuid::new_v4();
        let asset_id = Uuid::new_v4();

        let asset = service
            .create_raw_asset(
                asset_id,
                workspace_id,
                "Sales Data".to_string(),
                None,
                "UPLOAD",
                "/tmp/sales.csv".to_string(),
                serde_json::json!({}),
                vec![("sales.csv".to_string(), "CSV".to_string(), 1024)],
            )
            .await
            .unwrap();

        assert_eq!(asset.id, asset_id);
        let listed = service.list_assets(workspace_id).await.unwrap();
        assert_eq!(listed.len(), 1);

        let files = service.list_files(workspace_id, asset_id).await.unwrap();
        assert_eq!(files.len(), 1);

        let delete_res = service.delete_asset(workspace_id, asset_id).await.unwrap();
        assert!(delete_res.is_ok());
        let after_delete = service.list_assets(workspace_id).await.unwrap();
        assert!(after_delete.is_empty());
    }

    #[tokio::test]
    async fn list_files_returns_error_for_nonexistent_asset() {
        let repo = Arc::new(MockRawRepository::default());
        let service = RawAssetApplicationService::new(repo);
        let result = service.list_files(Uuid::new_v4(), Uuid::new_v4()).await;
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "Raw asset not found");
    }
}
