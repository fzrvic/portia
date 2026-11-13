use std::sync::Arc;

use uuid::Uuid;

use crate::modules::lake::LakeRepository;

use super::model::{safe_file_name, RawAsset, RawFile};
use super::repository::RawRepository;
use crate::modules::raw_assets::storage::RawStorageManager;

#[derive(Clone)]
pub struct RawAssetApplicationService {
    raw_repo: Arc<dyn RawRepository>,
    lake_repo: Arc<dyn LakeRepository>,
    raw_storage: Option<Arc<dyn RawStorageManager>>,
}

impl RawAssetApplicationService {
    pub fn new(raw_repo: Arc<dyn RawRepository>, lake_repo: Arc<dyn LakeRepository>) -> Self {
        Self {
            raw_repo,
            lake_repo,
            raw_storage: None,
        }
    }

    pub fn with_storage(
        raw_repo: Arc<dyn RawRepository>,
        lake_repo: Arc<dyn LakeRepository>,
        raw_storage: Arc<dyn RawStorageManager>,
    ) -> Self {
        Self {
            raw_repo,
            lake_repo,
            raw_storage: Some(raw_storage),
        }
    }

    pub async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, String> {
        self.raw_repo.list_assets(workspace_id).await
    }

    pub async fn list_files(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Vec<RawFile>, String> {
        self.ensure_asset(workspace_id, asset_id).await?;
        self.raw_repo.list_files(asset_id).await
    }

    pub async fn find_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAsset>, String> {
        self.raw_repo.find_raw_asset(workspace_id, asset_id).await
    }

    pub async fn ensure_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<RawAsset, String> {
        self.raw_repo
            .find_raw_asset(workspace_id, asset_id)
            .await?
            .ok_or_else(|| "Raw asset not found".to_string())
    }

    #[allow(clippy::too_many_arguments)]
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
    ) -> Result<RawAsset, String> {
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
    ) -> Result<RawAsset, String> {
        let valid_name = crate::modules::datasets::model::validate_name(&name)?;
        let file_name = std::path::Path::new(&original_path)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(&original_path);
        safe_file_name(file_name)?;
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

        if files.is_empty() {
            let _ = raw_storage.remove_asset_dir(asset_id).await;
            return Err("Uploaded archive contains no valid tabular data files".to_string());
        }

        let asset = match self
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
            let _ = raw_storage.remove_asset_dir(asset_id).await;
            return Err(e);
        }

        Ok(asset)
    }

    pub async fn delete_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        if self
            .asset_is_referenced_by_lake(workspace_id, asset_id)
            .await?
        {
            return Ok(Err(
                "Cannot delete asset because its files are still in the data lake".to_string(),
            ));
        }
        let res = self
            .raw_repo
            .delete_raw_asset(workspace_id, asset_id)
            .await?;
        if res.is_ok() {
            if let Some(storage) = &self.raw_storage {
                let _ = storage.delete_asset(asset_id).await;
            }
        }
        Ok(res)
    }

    pub async fn delete_asset_and_storage(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        self.ensure_asset(workspace_id, asset_id).await?;
        if self
            .asset_is_referenced_by_lake(workspace_id, asset_id)
            .await?
        {
            return Ok(Err(
                "Cannot delete asset because its files are still in the data lake".to_string(),
            ));
        }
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

    async fn asset_is_referenced_by_lake(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<bool, String> {
        self.lake_repo
            .is_raw_asset_referenced(workspace_id, asset_id)
            .await
    }

    pub async fn get_raw_files_by_ids(
        &self,
        workspace_id: Uuid,
        file_ids: &[Uuid],
    ) -> Result<Vec<RawFile>, String> {
        self.raw_repo
            .get_raw_files_by_ids(workspace_id, file_ids)
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    use super::super::model::{ImportProvider, RawAsset, RawAssetFormat, RawAssetName, RawFile};
    use super::super::repository::RawRepository;
    use super::RawAssetApplicationService;
    use crate::modules::lake::repository::MockLakeRepository;
    use crate::modules::raw_assets::storage::RawStorageManager;

    #[derive(Default)]
    struct MockRawRepository {
        assets: Mutex<Vec<RawAsset>>,
        files: Mutex<Vec<RawFile>>,
    }

    #[async_trait::async_trait]
    impl RawRepository for MockRawRepository {
        async fn has_source_key(
            &self,
            _workspace_id: Uuid,
            _source_key: &str,
        ) -> Result<bool, String> {
            Ok(false)
        }

        async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, String> {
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
        ) -> Result<Option<RawAsset>, String> {
            Ok(self
                .assets
                .lock()
                .unwrap()
                .iter()
                .find(|a| a.workspace_id == workspace_id && a.id == asset_id)
                .cloned())
        }

        async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFile>, String> {
            Ok(self
                .files
                .lock()
                .unwrap()
                .iter()
                .filter(|f| f.asset_id == asset_id)
                .cloned()
                .collect())
        }

        async fn get_raw_files_by_ids(
            &self,
            _workspace_id: Uuid,
            file_ids: &[Uuid],
        ) -> Result<Vec<RawFile>, String> {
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
            _description: Option<String>,
            _source_type: &str,
            original_path: String,
            _metadata: serde_json::Value,
            files: Vec<(String, String, i64)>,
        ) -> Result<RawAsset, String> {
            let mut domain_files = Vec::new();
            for (relative_path, _format, size_bytes) in files {
                let file = RawFile::new(
                    Uuid::new_v4(),
                    id,
                    &relative_path,
                    &relative_path,
                    size_bytes,
                    None,
                    chrono::Utc::now(),
                )?;
                self.files.lock().unwrap().push(file.clone());
                domain_files.push(file);
            }
            let aname = RawAssetName::new(&name)?;
            let format = RawAssetFormat::from_path(std::path::Path::new(&original_path))
                .unwrap_or(RawAssetFormat::Csv);
            let provider = ImportProvider::DirectUpload {
                file_name: name.clone(),
            };
            let total_size = domain_files.iter().map(|f| f.file_size_bytes).sum();
            let asset = RawAsset::new(
                id,
                workspace_id,
                aname,
                original_path,
                total_size,
                format,
                provider,
                domain_files,
                chrono::Utc::now(),
            )?;
            self.assets.lock().unwrap().push(asset.clone());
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
                .retain(|f| f.asset_id != asset_id);
            Ok(Ok(()))
        }
    }

    #[tokio::test]
    async fn raw_asset_service_lists_and_ensures_assets() {
        let repo = Arc::new(MockRawRepository::default());
        let mut lake = MockLakeRepository::new();
        lake.expect_is_raw_asset_referenced()
            .returning(|_, _| Box::pin(async { Ok(false) }));
        let service = RawAssetApplicationService::new(repo.clone(), Arc::new(lake));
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
    async fn raw_asset_service_blocks_deletion_when_referenced_by_the_lake() {
        let repo = Arc::new(MockRawRepository::default());
        let workspace_id = Uuid::new_v4();
        let asset_id = Uuid::new_v4();
        let _asset = repo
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
        let mut lake = MockLakeRepository::new();
        lake.expect_is_raw_asset_referenced()
            .returning(|_, _| Box::pin(async { Ok(true) }));
        let service = RawAssetApplicationService::new(repo.clone(), Arc::new(lake));

        let deletion = service.delete_asset(workspace_id, asset_id).await.unwrap();

        assert_eq!(
            deletion.unwrap_err(),
            "Cannot delete asset because its files are still in the data lake"
        );
        assert!(service
            .find_asset(workspace_id, asset_id)
            .await
            .unwrap()
            .is_some());
    }

    #[tokio::test]
    async fn list_files_returns_error_for_nonexistent_asset() {
        let repo = Arc::new(MockRawRepository::default());
        let service = RawAssetApplicationService::new(repo, Arc::new(MockLakeRepository::new()));
        let result = service.list_files(Uuid::new_v4(), Uuid::new_v4()).await;
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "Raw asset not found");
    }

    struct MockRawStorage {
        deleted: Mutex<Vec<Uuid>>,
    }

    #[async_trait::async_trait]
    impl RawStorageManager for MockRawStorage {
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
        let mut lake = MockLakeRepository::new();
        lake.expect_is_raw_asset_referenced()
            .returning(|_, _| Box::pin(async { Ok(false) }));
        let service =
            RawAssetApplicationService::with_storage(repo.clone(), Arc::new(lake), storage.clone());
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

        assert_eq!(asset.original_file_name.as_str(), "Uploaded Set");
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
