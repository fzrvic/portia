use std::sync::Arc;

use uuid::Uuid;

use crate::application::ports::{
    environment::{
        CreateEnvironmentInput, DataEnvironmentRecord, EnvironmentDatabaseProvisioner,
        EnvironmentRepository,
    },
    workspace::WorkspaceRepository,
};
use crate::domain::environments::ProviderType;

#[derive(Clone)]
pub struct EnvironmentProvisioningService {
    repository: Arc<dyn EnvironmentRepository>,
    provisioner: Arc<dyn EnvironmentDatabaseProvisioner>,
    workspace_repo: Arc<dyn WorkspaceRepository>,
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use chrono::Utc;

    #[derive(Default)]
    struct FakeRepository {
        records: Mutex<Vec<DataEnvironmentRecord>>,
    }

    #[async_trait::async_trait]
    impl EnvironmentRepository for FakeRepository {
        async fn list(&self, workspace_id: Uuid) -> Result<Vec<DataEnvironmentRecord>, String> {
            Ok(self
                .records
                .lock()
                .unwrap()
                .iter()
                .filter(|record| record.workspace_id == workspace_id)
                .cloned()
                .collect())
        }
        async fn find(
            &self,
            workspace_id: Uuid,
            environment_id: Uuid,
        ) -> Result<Option<DataEnvironmentRecord>, String> {
            Ok(self
                .records
                .lock()
                .unwrap()
                .iter()
                .find(|record| record.workspace_id == workspace_id && record.id == environment_id)
                .cloned())
        }
        async fn create(
            &self,
            workspace_id: Uuid,
            input: CreateEnvironmentInput,
        ) -> Result<DataEnvironmentRecord, String> {
            let provider = input.provider_type.parse::<ProviderType>()?;
            let record = DataEnvironmentRecord::new(
                Uuid::new_v4(),
                workspace_id,
                &input.name,
                provider,
                input.config,
                Utc::now(),
            )?;
            self.records.lock().unwrap().push(record.clone());
            Ok(record)
        }
        async fn update_config(
            &self,
            environment_id: Uuid,
            config: serde_json::Value,
        ) -> Result<DataEnvironmentRecord, String> {
            let mut records = self.records.lock().unwrap();
            let record = records
                .iter_mut()
                .find(|record| record.id == environment_id)
                .ok_or_else(|| "Data environment not found".to_string())?;
            record.config = config;
            Ok(record.clone())
        }
        async fn delete(&self, environment_id: Uuid) -> Result<(), String> {
            self.records
                .lock()
                .unwrap()
                .retain(|record| record.id != environment_id);
            Ok(())
        }
        async fn list_all(&self) -> Result<Vec<DataEnvironmentRecord>, String> {
            Ok(self.records.lock().unwrap().clone())
        }
        async fn legacy_workspace_ids(&self) -> Result<Vec<Uuid>, String> {
            Ok(vec![])
        }
        async fn delete_legacy(&self, _workspace_id: Uuid) -> Result<u64, String> {
            Ok(0)
        }
    }

    struct FailingProvisioner;

    #[async_trait::async_trait]
    impl EnvironmentDatabaseProvisioner for FailingProvisioner {
        async fn provision(
            &self,
            _environment_id: Uuid,
            _provider: ProviderType,
        ) -> Result<String, String> {
            Err("disk unavailable".to_string())
        }
    }

    #[tokio::test]
    async fn provisioning_failure_removes_environment_metadata() {
        let repository = Arc::new(FakeRepository::default());
        let workspace_repo = Arc::new(crate::application::ports::workspace::MockWorkspaceRepository::new());
        let service =
            EnvironmentProvisioningService::new(repository.clone(), Arc::new(FailingProvisioner), workspace_repo);
        let error = service
            .create(
                Uuid::new_v4(),
                CreateEnvironmentInput {
                    name: "Analytics".to_string(),
                    provider_type: "DUCKDB".to_string(),
                    config: None,
                },
            )
            .await
            .unwrap_err();

        assert_eq!(error, "disk unavailable");
        assert!(repository.list_all().await.unwrap().is_empty());
    }

    struct SuccessfulProvisioner;

    #[async_trait::async_trait]
    impl EnvironmentDatabaseProvisioner for SuccessfulProvisioner {
        async fn provision(
            &self,
            _environment_id: Uuid,
            _provider: ProviderType,
        ) -> Result<String, String> {
            Ok("/tmp/fake.db".to_string())
        }
    }

    #[tokio::test]
    async fn reconcile_legacy_environments_iterates_workspaces() {
        let repository = Arc::new(FakeRepository::default());
        let mut workspace_repo = crate::application::ports::workspace::MockWorkspaceRepository::new();
        let ws_id = Uuid::new_v4();
        let ws = crate::domain::workspaces::Workspace::new(
            ws_id,
            Uuid::new_v4(),
            "Default Workspace",
            None,
            None,
            Utc::now(),
        )
        .unwrap();
        workspace_repo
            .expect_list()
            .returning(move || {
                let w = ws.clone();
                Box::pin(async move { Ok(vec![w]) })
            });

        let service = EnvironmentProvisioningService::new(
            repository.clone(),
            Arc::new(SuccessfulProvisioner),
            Arc::new(workspace_repo),
        );

        let removed = service.reconcile_legacy_environments().await.unwrap();
        assert_eq!(removed, 0);

        let envs = repository.list(ws_id).await.unwrap();
        assert_eq!(envs.len(), 2);
        assert!(envs.iter().any(|e| e.provider_type == ProviderType::DuckDb));
        assert!(envs.iter().any(|e| e.provider_type == ProviderType::Sqlite));
    }
}

impl EnvironmentProvisioningService {
    pub fn new(
        repository: Arc<dyn EnvironmentRepository>,
        provisioner: Arc<dyn EnvironmentDatabaseProvisioner>,
        workspace_repo: Arc<dyn WorkspaceRepository>,
    ) -> Self {
        Self {
            repository,
            provisioner,
            workspace_repo,
        }
    }

    pub async fn create(
        &self,
        workspace_id: Uuid,
        input: CreateEnvironmentInput,
    ) -> Result<DataEnvironmentRecord, String> {
        let provider = input.provider_type.parse::<ProviderType>()?;
        let environment = self.repository.create(workspace_id, input).await?;
        let path = match self.provisioner.provision(environment.id, provider).await {
            Ok(path) => path,
            Err(error) => {
                let cleanup = self.repository.delete(environment.id).await.err();
                return Err(cleanup.map_or(error.clone(), |cleanup| {
                    format!("{error}; removing environment metadata failed: {cleanup}")
                }));
            }
        };
        let mut config = environment.config;
        config["db_path"] = serde_json::json!(path);
        match self.repository.update_config(environment.id, config).await {
            Ok(environment) => Ok(environment),
            Err(error) => {
                let cleanup = self.repository.delete(environment.id).await.err();
                Err(cleanup.map_or(error.clone(), |cleanup| {
                    format!("{error}; removing environment metadata failed: {cleanup}")
                }))
            }
        }
    }

    pub async fn ensure_defaults(&self, workspace_id: Uuid) -> Result<(), String> {
        let existing = self.repository.list(workspace_id).await?;
        for (provider, name) in [
            (ProviderType::DuckDb, "DuckDB Engine Environment"),
            (ProviderType::Sqlite, "SQLite Engine Environment"),
        ] {
            if !existing
                .iter()
                .any(|environment| environment.provider_type == provider)
            {
                self.create(
                    workspace_id,
                    CreateEnvironmentInput {
                        name: name.to_string(),
                        provider_type: provider.to_string(),
                        config: Some(serde_json::json!({})),
                    },
                )
                .await?;
            }
        }
        Ok(())
    }

    pub async fn provision_stable_databases(&self) -> Result<(), String> {
        for environment in self.repository.list_all().await? {
            let path = self
                .provisioner
                .provision(environment.id, environment.provider_type)
                .await?;
            let mut config = environment.config;
            config["db_path"] = serde_json::json!(path);
            self.repository
                .update_config(environment.id, config)
                .await?;
        }
        Ok(())
    }

    pub async fn reconcile_legacy_environments(&self) -> Result<u64, String> {
        for workspace in self.workspace_repo.list().await? {
            self.ensure_defaults(workspace.id).await?;
        }
        let mut removed = 0;
        for workspace_id in self.repository.legacy_workspace_ids().await? {
            self.ensure_defaults(workspace_id).await?;
            removed += self.repository.delete_legacy(workspace_id).await?;
        }
        Ok(removed)
    }
}
