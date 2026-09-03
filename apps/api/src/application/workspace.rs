use std::sync::Arc;
use uuid::Uuid;

use crate::application::ports::workspace::{
    UserRecord, WorkspaceDetailsRecord, WorkspaceFilesRecord, WorkspaceRecord, WorkspaceRepository,
    WorkspaceStorageCleaner,
};

#[derive(Clone)]
pub struct WorkspaceApplicationService {
    workspace_repo: Arc<dyn WorkspaceRepository>,
    storage_cleaner: Option<Arc<dyn WorkspaceStorageCleaner>>,
    environment_provisioning:
        Option<crate::application::environment_provisioning::EnvironmentProvisioningService>,
}

impl WorkspaceApplicationService {
    pub fn new(workspace_repo: Arc<dyn WorkspaceRepository>) -> Self {
        Self {
            workspace_repo,
            storage_cleaner: None,
            environment_provisioning: None,
        }
    }

    pub fn with_cleaner(
        workspace_repo: Arc<dyn WorkspaceRepository>,
        storage_cleaner: Arc<dyn WorkspaceStorageCleaner>,
    ) -> Self {
        Self {
            workspace_repo,
            storage_cleaner: Some(storage_cleaner),
            environment_provisioning: None,
        }
    }

    pub fn with_dependencies(
        workspace_repo: Arc<dyn WorkspaceRepository>,
        storage_cleaner: Arc<dyn WorkspaceStorageCleaner>,
        environment_repo: Arc<dyn crate::application::ports::environment::EnvironmentRepository>,
        provisioner: Arc<
            dyn crate::application::ports::environment::EnvironmentDatabaseProvisioner,
        >,
    ) -> Self {
        Self {
            workspace_repo: workspace_repo.clone(),
            storage_cleaner: Some(storage_cleaner),
            environment_provisioning: Some(
                crate::application::environment_provisioning::EnvironmentProvisioningService::new(
                    environment_repo,
                    provisioner,
                    workspace_repo,
                ),
            ),
        }
    }

    pub async fn get_default_user(&self) -> Result<Option<UserRecord>, String> {
        self.workspace_repo.default_user().await
    }

    pub async fn list_workspaces(&self) -> Result<Vec<WorkspaceRecord>, String> {
        self.workspace_repo.list().await
    }

    pub async fn list_workspaces_for_user(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<WorkspaceRecord>, String> {
        self.workspace_repo.list_for_user(user_id).await
    }

    pub async fn get_details(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<WorkspaceDetailsRecord>, String> {
        self.workspace_repo.details(workspace_id).await
    }

    pub async fn create_workspace(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<WorkspaceRecord, String> {
        let valid_name = crate::domain::workspaces::validate_workspace_name(name)?;
        let user = self
            .workspace_repo
            .default_user()
            .await?
            .ok_or_else(|| "Default user not found to create workspace".to_string())?;

        let workspace = self
            .workspace_repo
            .create_workspace(user.id, &valid_name, description)
            .await?;

        let engine = match self
            .workspace_repo
            .create_query_engine(
                workspace.id,
                "Backend DuckDB Engine",
                "DUCKDB",
                serde_json::json!({"execution": "backend"}),
            )
            .await
        {
            Ok(engine) => engine,
            Err(err) => {
                let _ = self.workspace_repo.delete(workspace.id).await;
                return Err(err);
            }
        };

        if let Err(err) = self
            .workspace_repo
            .create_storage(
                workspace.id,
                Some(engine.id),
                "Backend File Storage",
                "BACKEND_FILE",
                serde_json::json!({"type": "filesystem"}),
            )
            .await
        {
            let _ = self.workspace_repo.delete(workspace.id).await;
            return Err(err);
        }

        if let Some(provisioning) = &self.environment_provisioning {
            if let Err(error) = provisioning.ensure_defaults(workspace.id).await {
                let _ = self.workspace_repo.delete(workspace.id).await;
                return Err(error);
            }
        }
        Ok(workspace)
    }

    pub async fn seed_default_data(&self) -> Result<(), String> {
        if self.workspace_repo.default_user().await?.is_none() {
            let user = self
                .workspace_repo
                .create_user("developer@learnsql.io", "Dev User")
                .await?;
            let workspace = self
                .create_workspace(
                    "Default Workspace",
                    Some("Main interactive SQL workbench workspace"),
                )
                .await?;
            println!(
                "✅ Seeding complete! User ID: {}, Workspace ID: {}",
                user.id, workspace.id
            );
        }
        Ok(())
    }

    pub async fn delete_workspace(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<WorkspaceFilesRecord>, String> {
        let files = self.workspace_repo.delete(workspace_id).await?;
        if let Some(files) = &files {
            if let Some(cleaner) = &self.storage_cleaner {
                cleaner
                    .cleanup_workspace_storage(workspace_id, files)
                    .await?;
            }
        }
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    use super::WorkspaceApplicationService;
    use crate::application::ports::workspace::{
        QueryEngineRecord, StorageRecord, UserRecord, WorkspaceDetailsRecord, WorkspaceFilesRecord,
        WorkspaceRecord, WorkspaceRepository,
    };

    struct MockWorkspaceRepository {
        user: Mutex<Option<UserRecord>>,
        workspaces: Mutex<Vec<WorkspaceRecord>>,
        engines: Mutex<Vec<QueryEngineRecord>>,
        storages: Mutex<Vec<StorageRecord>>,
    }

    impl MockWorkspaceRepository {
        fn new(user: Option<UserRecord>) -> Self {
            Self {
                user: Mutex::new(user),
                workspaces: Mutex::new(Vec::new()),
                engines: Mutex::new(Vec::new()),
                storages: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait::async_trait]
    impl WorkspaceRepository for MockWorkspaceRepository {
        async fn default_user(&self) -> Result<Option<UserRecord>, String> {
            Ok(self.user.lock().unwrap().clone())
        }

        async fn create_user(&self, email: &str, name: &str) -> Result<UserRecord, String> {
            let u = UserRecord {
                id: Uuid::new_v4(),
                email: email.to_string(),
                name: name.to_string(),
                created_at: chrono::Utc::now(),
            };
            *self.user.lock().unwrap() = Some(u.clone());
            Ok(u)
        }

        async fn list(&self) -> Result<Vec<WorkspaceRecord>, String> {
            Ok(self.workspaces.lock().unwrap().clone())
        }

        async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<WorkspaceRecord>, String> {
            Ok(self
                .workspaces
                .lock()
                .unwrap()
                .iter()
                .filter(|w| w.user_id == user_id)
                .cloned()
                .collect())
        }

        async fn create_workspace(
            &self,
            user_id: Uuid,
            name: &str,
            description: Option<&str>,
        ) -> Result<WorkspaceRecord, String> {
            let ws = WorkspaceRecord {
                id: Uuid::new_v4(),
                user_id,
                name: name.to_string(),
                slug: name.to_lowercase().replace(' ', "-"),
                description: description.map(String::from),
                created_at: chrono::Utc::now(),
            };
            self.workspaces.lock().unwrap().push(ws.clone());
            Ok(ws)
        }

        async fn create_query_engine(
            &self,
            workspace_id: Uuid,
            name: &str,
            engine_type: &str,
            config: serde_json::Value,
        ) -> Result<QueryEngineRecord, String> {
            let engine = QueryEngineRecord {
                id: Uuid::new_v4(),
                workspace_id,
                name: name.to_string(),
                engine_type: engine_type.to_string(),
                config,
                created_at: chrono::Utc::now(),
            };
            self.engines.lock().unwrap().push(engine.clone());
            Ok(engine)
        }

        async fn create_storage(
            &self,
            workspace_id: Uuid,
            engine_id: Option<Uuid>,
            name: &str,
            storage_type: &str,
            config: serde_json::Value,
        ) -> Result<StorageRecord, String> {
            let storage = StorageRecord {
                id: Uuid::new_v4(),
                workspace_id,
                engine_id,
                name: name.to_string(),
                storage_type: storage_type.to_string(),
                config,
                created_at: chrono::Utc::now(),
            };
            self.storages.lock().unwrap().push(storage.clone());
            Ok(storage)
        }

        async fn details(
            &self,
            workspace_id: Uuid,
        ) -> Result<Option<WorkspaceDetailsRecord>, String> {
            let workspaces = self.workspaces.lock().unwrap();
            let ws = workspaces.iter().find(|w| w.id == workspace_id);
            let engines = self
                .engines
                .lock()
                .unwrap()
                .iter()
                .filter(|e| e.workspace_id == workspace_id)
                .cloned()
                .collect();
            let storages = self
                .storages
                .lock()
                .unwrap()
                .iter()
                .filter(|s| s.workspace_id == workspace_id)
                .cloned()
                .collect();
            Ok(ws.map(|w| WorkspaceDetailsRecord {
                workspace: w.clone(),
                engines,
                storages,
            }))
        }

        async fn delete(&self, workspace_id: Uuid) -> Result<Option<WorkspaceFilesRecord>, String> {
            let mut workspaces = self.workspaces.lock().unwrap();
            let index = workspaces.iter().position(|w| w.id == workspace_id);
            if let Some(idx) = index {
                workspaces.remove(idx);
                self.engines.lock().unwrap().retain(|e| e.workspace_id != workspace_id);
                self.storages.lock().unwrap().retain(|s| s.workspace_id != workspace_id);
                Ok(Some(WorkspaceFilesRecord {
                    raw_asset_ids: vec![],
                    environment_ids: vec![],
                }))
            } else {
                Ok(None)
            }
        }
    }

    #[tokio::test]
    async fn workspace_service_creates_and_fetches_details() {
        let user = UserRecord {
            id: Uuid::new_v4(),
            email: "dev@learnsql.com".to_string(),
            name: "Dev User".to_string(),
            created_at: chrono::Utc::now(),
        };
        let user_id = user.id;
        let repo = Arc::new(MockWorkspaceRepository::new(Some(user)));
        let service = WorkspaceApplicationService::new(repo);

        let ws = service
            .create_workspace("Analytics Workspace", Some("Data analytics"))
            .await
            .unwrap();
        assert_eq!(ws.name, "Analytics Workspace");

        let user_workspaces = service.list_workspaces_for_user(user_id).await.unwrap();
        assert_eq!(user_workspaces.len(), 1);
        assert_eq!(user_workspaces[0].name, "Analytics Workspace");

        let details = service.get_details(ws.id).await.unwrap();
        assert!(details.is_some());
        let d = details.unwrap();
        assert_eq!(d.workspace.name, "Analytics Workspace");
        assert_eq!(d.engines.len(), 1);
        assert_eq!(d.engines[0].name, "Backend DuckDB Engine");
        assert_eq!(d.storages.len(), 1);
        assert_eq!(d.storages[0].name, "Backend File Storage");

        let files = service.delete_workspace(ws.id).await.unwrap();
        assert!(files.is_some());
        assert!(files.unwrap().raw_asset_ids.is_empty());
    }

    #[tokio::test]
    async fn workspace_service_seeds_default_data() {
        let repo = Arc::new(MockWorkspaceRepository::new(None));
        let service = WorkspaceApplicationService::new(repo.clone());

        service.seed_default_data().await.unwrap();

        let default_user = repo.default_user().await.unwrap();
        assert!(default_user.is_some());
        let user = default_user.unwrap();
        assert_eq!(user.email, "developer@learnsql.io");

        let workspaces = repo.list().await.unwrap();
        assert_eq!(workspaces.len(), 1);
        assert_eq!(workspaces[0].name, "Default Workspace");
    }

    struct MockStorageCleaner {
        cleaned: Mutex<Vec<Uuid>>,
    }

    #[async_trait::async_trait]
    impl crate::application::ports::workspace::WorkspaceStorageCleaner for MockStorageCleaner {
        async fn cleanup_workspace_storage(
            &self,
            workspace_id: Uuid,
            _files: &WorkspaceFilesRecord,
        ) -> Result<(), String> {
            self.cleaned.lock().unwrap().push(workspace_id);
            Ok(())
        }
    }

    #[tokio::test]
    async fn workspace_service_deletes_and_cleans_storage() {
        let user = UserRecord {
            id: Uuid::new_v4(),
            email: "dev@learnsql.com".to_string(),
            name: "Dev User".to_string(),
            created_at: chrono::Utc::now(),
        };
        let repo = Arc::new(MockWorkspaceRepository::new(Some(user)));
        let cleaner = Arc::new(MockStorageCleaner {
            cleaned: Mutex::new(Vec::new()),
        });
        let service = WorkspaceApplicationService::with_cleaner(repo, cleaner.clone());

        let ws = service
            .create_workspace("Cleaned Workspace", None)
            .await
            .unwrap();

        let files = service.delete_workspace(ws.id).await.unwrap();
        assert!(files.is_some());
        assert_eq!(cleaner.cleaned.lock().unwrap().len(), 1);
        assert_eq!(cleaner.cleaned.lock().unwrap()[0], ws.id);
    }

    #[tokio::test]
    async fn create_workspace_validates_empty_name() {
        let repo = Arc::new(MockWorkspaceRepository::new(None));
        let service = WorkspaceApplicationService::new(repo);

        let result = service.create_workspace("   ", None).await;
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err(),
            "Workspace name cannot be empty".to_string()
        );
    }
}
