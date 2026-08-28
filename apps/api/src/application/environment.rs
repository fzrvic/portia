use std::sync::Arc;
use uuid::Uuid;

use crate::application::ports::environment::{
    CreateEnvironmentInput, DataEnvironmentRecord, EnvironmentRepository,
};

#[derive(Clone)]
pub struct EnvironmentApplicationService {
    environment_repo: Arc<dyn EnvironmentRepository>,
}

impl EnvironmentApplicationService {
    pub fn new(environment_repo: Arc<dyn EnvironmentRepository>) -> Self {
        Self { environment_repo }
    }

    pub async fn list_environments(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<DataEnvironmentRecord>, String> {
        self.environment_repo.list(workspace_id).await
    }

    pub async fn find_environment(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Option<DataEnvironmentRecord>, String> {
        self.environment_repo
            .find(workspace_id, environment_id)
            .await
    }

    pub async fn ensure_environment(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<DataEnvironmentRecord, String> {
        self.environment_repo
            .find(workspace_id, environment_id)
            .await?
            .ok_or_else(|| "Data environment not found".to_string())
    }

    pub async fn create_environment(
        &self,
        workspace_id: Uuid,
        input: CreateEnvironmentInput,
    ) -> Result<DataEnvironmentRecord, String> {
        self.environment_repo.create(workspace_id, input).await
    }

    pub async fn ensure_default_environments(&self, workspace_id: Uuid) -> Result<(), String> {
        self.environment_repo
            .ensure_default_environments(workspace_id)
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    use super::EnvironmentApplicationService;
    use crate::application::ports::environment::{
        CreateEnvironmentInput, DataEnvironmentRecord, EnvironmentRepository,
    };

    #[derive(Default)]
    struct MockEnvironmentRepository {
        environments: Mutex<Vec<DataEnvironmentRecord>>,
    }

    #[async_trait::async_trait]
    impl EnvironmentRepository for MockEnvironmentRepository {
        async fn list(&self, workspace_id: Uuid) -> Result<Vec<DataEnvironmentRecord>, String> {
            Ok(self
                .environments
                .lock()
                .unwrap()
                .iter()
                .filter(|e| e.workspace_id == workspace_id)
                .cloned()
                .collect())
        }

        async fn find(
            &self,
            workspace_id: Uuid,
            environment_id: Uuid,
        ) -> Result<Option<DataEnvironmentRecord>, String> {
            Ok(self
                .environments
                .lock()
                .unwrap()
                .iter()
                .find(|e| e.workspace_id == workspace_id && e.id == environment_id)
                .cloned())
        }

        async fn create(
            &self,
            workspace_id: Uuid,
            input: CreateEnvironmentInput,
        ) -> Result<DataEnvironmentRecord, String> {
            let env = DataEnvironmentRecord {
                id: Uuid::new_v4(),
                workspace_id,
                name: input.name,
                provider_type: input.provider_type,
                engine_type: "DUCKDB_FILE".to_string(),
                storage_type: "BACKEND_FILE".to_string(),
                config: input.config.unwrap_or(serde_json::json!({})),
                created_at: chrono::Utc::now(),
            };
            self.environments.lock().unwrap().push(env.clone());
            Ok(env)
        }

        async fn provision_stable_databases(&self) -> Result<(), String> {
            Ok(())
        }

        async fn ensure_default_environments(&self, _workspace_id: Uuid) -> Result<(), String> {
            Ok(())
        }

        async fn reconcile_legacy_environments(&self) -> Result<u64, String> {
            Ok(0)
        }
    }

    #[tokio::test]
    async fn environment_service_creates_and_fetches_environments() {
        let repo = Arc::new(MockEnvironmentRepository::default());
        let service = EnvironmentApplicationService::new(repo);
        let workspace_id = Uuid::new_v4();

        let env = service
            .create_environment(
                workspace_id,
                CreateEnvironmentInput {
                    name: "Analytics DuckDB".to_string(),
                    provider_type: "DUCKDB".to_string(),
                    config: Some(serde_json::json!({"db_path": "/tmp/duck.db"})),
                },
            )
            .await
            .unwrap();

        assert_eq!(env.name, "Analytics DuckDB");
        let list = service.list_environments(workspace_id).await.unwrap();
        assert_eq!(list.len(), 1);

        let ensured = service
            .ensure_environment(workspace_id, env.id)
            .await
            .unwrap();
        assert_eq!(ensured.id, env.id);

        let not_found = service
            .ensure_environment(workspace_id, Uuid::new_v4())
            .await;
        assert!(not_found.is_err());
        assert_eq!(not_found.unwrap_err(), "Data environment not found");
    }
}
