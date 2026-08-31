use std::sync::Arc;
use uuid::Uuid;

use crate::application::ports::environment::{
    CreateEnvironmentInput, DataEnvironmentRecord, EnvironmentRepository,
    EnvironmentSchemaInspector, TableSchemaRecord,
};

#[derive(Clone)]
pub struct EnvironmentApplicationService {
    environment_repo: Arc<dyn EnvironmentRepository>,
    schema_inspector: Option<Arc<dyn EnvironmentSchemaInspector>>,
    provisioning:
        Option<crate::application::environment_provisioning::EnvironmentProvisioningService>,
}

impl EnvironmentApplicationService {
    pub fn new(environment_repo: Arc<dyn EnvironmentRepository>) -> Self {
        Self {
            environment_repo,
            schema_inspector: None,
            provisioning: None,
        }
    }

    pub fn with_inspector(
        environment_repo: Arc<dyn EnvironmentRepository>,
        schema_inspector: Arc<dyn EnvironmentSchemaInspector>,
    ) -> Self {
        Self {
            environment_repo,
            schema_inspector: Some(schema_inspector),
            provisioning: None,
        }
    }

    pub fn with_dependencies(
        environment_repo: Arc<dyn EnvironmentRepository>,
        schema_inspector: Arc<dyn EnvironmentSchemaInspector>,
        provisioner: Arc<
            dyn crate::application::ports::environment::EnvironmentDatabaseProvisioner,
        >,
    ) -> Self {
        Self {
            provisioning: Some(
                crate::application::environment_provisioning::EnvironmentProvisioningService::new(
                    environment_repo.clone(),
                    provisioner,
                ),
            ),
            environment_repo,
            schema_inspector: Some(schema_inspector),
        }
    }

    pub async fn get_schema(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Vec<TableSchemaRecord>, String> {
        let env = self
            .ensure_environment(workspace_id, environment_id)
            .await?;
        let db_path = env
            .config
            .get("db_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Environment database path is not configured".to_string())?;
        let inspector = self
            .schema_inspector
            .as_ref()
            .ok_or_else(|| "Schema inspector not configured".to_string())?;
        inspector
            .inspect_schema(env.provider_type()?, db_path.to_string())
            .await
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
        let valid_name = crate::domain::environments::validate_environment_name(&input.name)?;
        let valid_provider = input
            .provider_type
            .parse::<crate::domain::environments::ProviderType>()?;
        let input = CreateEnvironmentInput {
            name: valid_name,
            provider_type: valid_provider.as_str().to_string(),
            config: input.config,
        };
        if let Some(provisioning) = &self.provisioning {
            provisioning.create(workspace_id, input).await
        } else {
            self.environment_repo.create(workspace_id, input).await
        }
    }

    pub async fn ensure_default_environments(&self, workspace_id: Uuid) -> Result<(), String> {
        self.provisioning
            .as_ref()
            .ok_or_else(|| "Environment provisioner not configured".to_string())?
            .ensure_defaults(workspace_id)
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

        async fn update_config(
            &self,
            environment_id: Uuid,
            config: serde_json::Value,
        ) -> Result<DataEnvironmentRecord, String> {
            let mut environments = self.environments.lock().unwrap();
            let environment = environments
                .iter_mut()
                .find(|environment| environment.id == environment_id)
                .ok_or_else(|| "Data environment not found".to_string())?;
            environment.config = config;
            Ok(environment.clone())
        }

        async fn delete(&self, environment_id: Uuid) -> Result<(), String> {
            self.environments
                .lock()
                .unwrap()
                .retain(|environment| environment.id != environment_id);
            Ok(())
        }

        async fn list_all(&self) -> Result<Vec<DataEnvironmentRecord>, String> {
            Ok(self.environments.lock().unwrap().clone())
        }

        async fn workspace_ids(&self) -> Result<Vec<Uuid>, String> {
            Ok(vec![])
        }
        async fn legacy_workspace_ids(&self) -> Result<Vec<Uuid>, String> {
            Ok(vec![])
        }
        async fn delete_legacy(&self, _workspace_id: Uuid) -> Result<u64, String> {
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

    struct MockInspector;

    #[async_trait::async_trait]
    impl crate::application::ports::environment::EnvironmentSchemaInspector for MockInspector {
        async fn inspect_schema(
            &self,
            _provider_type: crate::domain::environments::ProviderType,
            _db_path: String,
        ) -> Result<Vec<crate::application::ports::environment::TableSchemaRecord>, String>
        {
            Ok(vec![
                crate::application::ports::environment::TableSchemaRecord {
                    name: "users".to_string(),
                    columns: vec![crate::application::ports::environment::ColumnSchemaRecord {
                        name: "id".to_string(),
                        data_type: "INTEGER".to_string(),
                        primary_key: false,
                    }],
                },
            ])
        }
    }

    #[tokio::test]
    async fn environment_service_inspects_schema() {
        let repo = Arc::new(MockEnvironmentRepository::default());
        let inspector = Arc::new(MockInspector);
        let service = EnvironmentApplicationService::with_inspector(repo, inspector);
        let workspace_id = Uuid::new_v4();

        let env = service
            .create_environment(
                workspace_id,
                CreateEnvironmentInput {
                    name: "DuckDB Test".to_string(),
                    provider_type: "DUCKDB".to_string(),
                    config: Some(serde_json::json!({"db_path": "/tmp/test.duckdb"})),
                },
            )
            .await
            .unwrap();

        let schema = service.get_schema(workspace_id, env.id).await.unwrap();
        assert_eq!(schema.len(), 1);
        assert_eq!(schema[0].name, "users");
    }

    #[tokio::test]
    async fn environment_service_validates_name_and_provider() {
        let repo = Arc::new(MockEnvironmentRepository::default());
        let service = EnvironmentApplicationService::new(repo);
        let workspace_id = Uuid::new_v4();

        let empty_name_err = service
            .create_environment(
                workspace_id,
                CreateEnvironmentInput {
                    name: "   ".to_string(),
                    provider_type: "DUCKDB".to_string(),
                    config: None,
                },
            )
            .await
            .unwrap_err();
        assert_eq!(empty_name_err, "Environment name cannot be empty");

        let invalid_provider_err = service
            .create_environment(
                workspace_id,
                CreateEnvironmentInput {
                    name: "Valid Name".to_string(),
                    provider_type: "UNKNOWN_DB".to_string(),
                    config: None,
                },
            )
            .await
            .unwrap_err();
        assert!(invalid_provider_err.contains("Unsupported provider type"));
    }
}
