use std::sync::Arc;
use uuid::Uuid;

use crate::application::ports::raw::{
    RawAssetRecord, RawFileRecord, RawRepository, RawStorageManager,
};

#[derive(Clone)]
pub struct RawAssetApplicationService {
    raw_repo: Arc<dyn RawRepository>,
    raw_storage: Option<Arc<dyn RawStorageManager>>,
}

impl RawAssetApplicationService {
    pub fn new(raw_repo: Arc<dyn RawRepository>) -> Self {
        Self {
            raw_repo,
            raw_storage: None,
        }
    }

    pub fn with_storage(
        raw_repo: Arc<dyn RawRepository>,
        raw_storage: Arc<dyn RawStorageManager>,
    ) -> Self {
        Self {
            raw_repo,
            raw_storage: Some(raw_storage),
        }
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

    pub async fn process_uploaded_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        name: String,
        description: Option<String>,
        original_path: String,
    ) -> Result<RawAssetRecord, String> {
        let valid_name = crate::domain::datasets::validate_name(&name)?;
        let file_name = std::path::Path::new(&original_path)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(&original_path);
        crate::domain::raw_assets::safe_file_name(file_name)?;
        let raw_storage = self
            .raw_storage
            .as_ref()
            .ok_or_else(|| "Raw storage not configured".to_string())?;

        let files = match raw_storage.discover_files(asset_id).await {
            Ok(f) => f,
            Err(e) => {
                let _ = raw_storage.remove_asset_dir(asset_id).await;
                return Err(e);
            }
        };

        let asset = match self
            .raw_repo
            .create_raw_asset(
                asset_id,
                workspace_id,
                valid_name,
                description,
                "UPLOAD",
                original_path,
                serde_json::json!({}),
                files,
            )
            .await
        {
            Ok(a) => a,
            Err(e) => {
                let _ = raw_storage.remove_asset_dir(asset_id).await;
                return Err(e);
            }
        };

        if let Err(e) = raw_storage.upload_asset(asset_id).await {
            let _ = self.raw_repo.delete_raw_asset(workspace_id, asset_id).await;
            let _ = raw_storage.remove_asset_dir(asset_id).await;
            return Err(e);
        }

        let _ = raw_storage.remove_asset_dir(asset_id).await;
        Ok(asset)
    }

    pub async fn delete_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        self.ensure_asset(workspace_id, asset_id).await?;
        self.raw_repo.delete_raw_asset(workspace_id, asset_id).await
    }

    pub async fn delete_asset_and_storage(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        self.ensure_asset(workspace_id, asset_id).await?;
        let res = self
            .raw_repo
            .delete_raw_asset(workspace_id, asset_id)
            .await?;
        if res.is_ok() {
            if let Some(storage) = &self.raw_storage {
                let _ = storage.delete_asset(asset_id).await;
                let _ = storage.remove_asset_dir(asset_id).await;
            }
        }
        Ok(res)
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

    struct MockRawStorage {
        deleted: Mutex<Vec<Uuid>>,
    }

    #[async_trait::async_trait]
    impl crate::application::ports::raw::RawStorageManager for MockRawStorage {
        fn asset_dir(&self, asset_id: Uuid) -> std::path::PathBuf {
            std::path::PathBuf::from(format!("/tmp/mock_asset_{asset_id}"))
        }

        fn original_path(
            &self,
            asset_id: Uuid,
            file_name: &str,
        ) -> Result<std::path::PathBuf, String> {
            Ok(std::path::PathBuf::from(format!(
                "/tmp/mock_asset_{asset_id}/{file_name}"
            )))
        }

        fn max_upload_bytes(&self) -> usize {
            1024 * 1024
        }

        async fn unpack_or_copy(
            &self,
            _asset_id: Uuid,
            _original: &std::path::Path,
        ) -> Result<(), String> {
            Ok(())
        }

        async fn is_archive(&self, _original: &std::path::Path) -> Result<bool, String> {
            Ok(false)
        }

        async fn discover_files(
            &self,
            _asset_id: Uuid,
        ) -> Result<Vec<(String, String, i64)>, String> {
            Ok(vec![("data.csv".to_string(), "CSV".to_string(), 100)])
        }

        async fn hydrate_asset(&self, _asset_id: Uuid) -> Result<(), String> {
            Ok(())
        }

        async fn upload_asset(&self, _asset_id: Uuid) -> Result<(), String> {
            Ok(())
        }

        async fn delete_asset(&self, asset_id: Uuid) -> Result<(), String> {
            self.deleted.lock().unwrap().push(asset_id);
            Ok(())
        }

        async fn remove_asset_dir(&self, _asset_id: Uuid) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn raw_asset_service_processes_and_deletes_with_storage() {
        let repo = Arc::new(MockRawRepository::default());
        let storage = Arc::new(MockRawStorage {
            deleted: Mutex::new(Vec::new()),
        });
        let service = RawAssetApplicationService::with_storage(repo.clone(), storage.clone());
        let workspace_id = Uuid::new_v4();
        let asset_id = Uuid::new_v4();

        let asset = service
            .process_uploaded_asset(
                workspace_id,
                asset_id,
                "Uploaded Set".to_string(),
                None,
                "/tmp/upload.csv".to_string(),
            )
            .await
            .unwrap();

        assert_eq!(asset.name, "Uploaded Set");
        let files = service.list_files(workspace_id, asset.id).await.unwrap();
        assert_eq!(files.len(), 1);

        let del_res = service
            .delete_asset_and_storage(workspace_id, asset.id)
            .await
            .unwrap();
        assert!(del_res.is_ok());
        assert_eq!(storage.deleted.lock().unwrap().as_slice(), &[asset.id]);
    }
}
