use std::sync::Arc;
use uuid::Uuid;

use crate::application::ports::workspace::{
    UserRecord, WorkspaceDetailsRecord, WorkspaceFilesRecord, WorkspaceRecord, WorkspaceRepository,
};

#[derive(Clone)]
pub struct WorkspaceApplicationService {
    workspace_repo: Arc<dyn WorkspaceRepository>,
}

impl WorkspaceApplicationService {
    pub fn new(workspace_repo: Arc<dyn WorkspaceRepository>) -> Self {
        Self { workspace_repo }
    }

    pub async fn get_default_user(&self) -> Result<Option<UserRecord>, String> {
        self.workspace_repo.default_user().await
    }

    pub async fn list_workspaces(&self) -> Result<Vec<WorkspaceRecord>, String> {
        self.workspace_repo.list().await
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
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err("Workspace name cannot be empty".to_string());
        }
        self.workspace_repo
            .create_for_default_user(trimmed_name, description)
            .await?
            .ok_or_else(|| "Default user not found to create workspace".to_string())
    }

    pub async fn delete_workspace(
        &self,
        workspace_id: Uuid,
    ) -> Result<WorkspaceFilesRecord, String> {
        self.workspace_repo
            .delete(workspace_id)
            .await?
            .ok_or_else(|| "Workspace not found".to_string())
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
        user: Option<UserRecord>,
        workspaces: Mutex<Vec<WorkspaceRecord>>,
    }

    #[async_trait::async_trait]
    impl WorkspaceRepository for MockWorkspaceRepository {
        async fn default_user(&self) -> Result<Option<UserRecord>, String> {
            Ok(self.user.clone())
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

        async fn create_for_user(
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

        async fn details(
            &self,
            workspace_id: Uuid,
        ) -> Result<Option<WorkspaceDetailsRecord>, String> {
            let workspaces = self.workspaces.lock().unwrap();
            let ws = workspaces.iter().find(|w| w.id == workspace_id);
            Ok(ws.map(|w| WorkspaceDetailsRecord {
                workspace: w.clone(),
                engines: vec![QueryEngineRecord {
                    id: Uuid::new_v4(),
                    workspace_id,
                    name: "default-engine".to_string(),
                    engine_type: "DUCKDB".to_string(),
                    config: serde_json::json!({}),
                    created_at: chrono::Utc::now(),
                }],
                storages: vec![StorageRecord {
                    id: Uuid::new_v4(),
                    workspace_id,
                    engine_id: None,
                    name: "default-storage".to_string(),
                    storage_type: "LOCAL".to_string(),
                    config: serde_json::json!({}),
                    created_at: chrono::Utc::now(),
                }],
            }))
        }

        async fn create_for_default_user(
            &self,
            name: &str,
            description: Option<&str>,
        ) -> Result<Option<WorkspaceRecord>, String> {
            let Some(user) = &self.user else {
                return Ok(None);
            };
            let ws = WorkspaceRecord {
                id: Uuid::new_v4(),
                user_id: user.id,
                name: name.to_string(),
                slug: name.to_lowercase().replace(' ', "-"),
                description: description.map(String::from),
                created_at: chrono::Utc::now(),
            };
            self.workspaces.lock().unwrap().push(ws.clone());
            Ok(Some(ws))
        }

        async fn delete(&self, workspace_id: Uuid) -> Result<Option<WorkspaceFilesRecord>, String> {
            let mut workspaces = self.workspaces.lock().unwrap();
            let index = workspaces.iter().position(|w| w.id == workspace_id);
            if let Some(idx) = index {
                workspaces.remove(idx);
                Ok(Some(WorkspaceFilesRecord {
                    raw_asset_ids: vec![],
                    environment_ids: vec![],
                }))
            } else {
                Ok(None)
            }
        }

        async fn seed_default_data(&self) -> Result<(), String> {
            Ok(())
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
        let repo = Arc::new(MockWorkspaceRepository {
            user: Some(user),
            workspaces: Mutex::new(Vec::new()),
        });
        let service = WorkspaceApplicationService::new(repo);

        let ws = service
            .create_workspace("Analytics Workspace", Some("Data analytics"))
            .await
            .unwrap();
        assert_eq!(ws.name, "Analytics Workspace");

        let details = service.get_details(ws.id).await.unwrap();
        assert!(details.is_some());
        assert_eq!(details.unwrap().workspace.name, "Analytics Workspace");

        let files = service.delete_workspace(ws.id).await.unwrap();
        assert!(files.raw_asset_ids.is_empty());
    }

    #[tokio::test]
    async fn create_workspace_validates_empty_name() {
        let repo = Arc::new(MockWorkspaceRepository {
            user: None,
            workspaces: Mutex::new(Vec::new()),
        });
        let service = WorkspaceApplicationService::new(repo);

        let result = service.create_workspace("   ", None).await;
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "Workspace name cannot be empty");
    }
}
