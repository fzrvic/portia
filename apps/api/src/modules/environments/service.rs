use std::sync::Arc;
use uuid::Uuid;

use super::model::{
    validate_environment_name, CreateEnvironmentInput, DataEnvironment, ProviderType, TableSchema,
};
use super::provisioning::EnvironmentProvisioningService;
use super::repository::EnvironmentRepository;
use crate::modules::environments::provisioning::EnvironmentDatabaseProvisioner;
use crate::modules::environments::schema::EnvironmentSchemaInspector;

#[derive(Clone)]
pub struct EnvironmentService {
    environment_repo: Arc<dyn EnvironmentRepository>,
    schema_inspector: Option<Arc<dyn EnvironmentSchemaInspector>>,
    provisioning: Option<EnvironmentProvisioningService>,
}

pub type EnvironmentApplicationService = EnvironmentService;

impl EnvironmentService {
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
        provisioner: Arc<dyn EnvironmentDatabaseProvisioner>,
    ) -> Self {
        Self {
            provisioning: Some(EnvironmentProvisioningService::new(
                environment_repo.clone(),
                provisioner,
            )),
            environment_repo,
            schema_inspector: Some(schema_inspector),
        }
    }

    pub async fn get_schema(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Vec<TableSchema>, String> {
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
            .inspect_schema(env.provider_type, db_path.to_string())
            .await
    }

    pub async fn list_environments(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<DataEnvironment>, String> {
        self.environment_repo.list(workspace_id).await
    }

    pub async fn find_environment(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Option<DataEnvironment>, String> {
        self.environment_repo
            .find(workspace_id, environment_id)
            .await
    }

    pub async fn ensure_environment(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<DataEnvironment, String> {
        self.environment_repo
            .find(workspace_id, environment_id)
            .await?
            .ok_or_else(|| "Data environment not found".to_string())
    }

    pub async fn create_environment(
        &self,
        workspace_id: Uuid,
        input: CreateEnvironmentInput,
    ) -> Result<DataEnvironment, String> {
        let valid_name = validate_environment_name(&input.name)?;
        let valid_provider = input.provider_type.parse::<ProviderType>()?;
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

    use super::EnvironmentService;
    use crate::modules::environments::model::{
        ColumnSchema, CreateEnvironmentInput, DataEnvironment, ProviderType, TableSchema,
    };
    use crate::modules::environments::repository::EnvironmentRepository;
    use crate::modules::environments::schema::EnvironmentSchemaInspector;

    #[derive(Default)]
    struct MockEnvironmentRepository {
        environments: Mutex<Vec<DataEnvironment>>,
    }

    #[async_trait::async_trait]
    impl EnvironmentRepository for MockEnvironmentRepository {
        async fn list(&self, workspace_id: Uuid) -> Result<Vec<DataEnvironment>, String> {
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
        ) -> Result<Option<DataEnvironment>, String> {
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
        ) -> Result<DataEnvironment, String> {
            let provider = input.provider_type.parse()?;
            let env = DataEnvironment::new(
                Uuid::new_v4(),
                workspace_id,
                &input.name,
                provider,
                input.config,
                chrono::Utc::now(),
            )?;
            self.environments.lock().unwrap().push(env.clone());
            Ok(env)
        }

        async fn update_config(
            &self,
            environment_id: Uuid,
            config: serde_json::Value,
        ) -> Result<DataEnvironment, String> {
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

        async fn list_all(&self) -> Result<Vec<DataEnvironment>, String> {
            Ok(self.environments.lock().unwrap().clone())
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
        let service = EnvironmentService::new(repo);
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
    impl EnvironmentSchemaInspector for MockInspector {
        async fn inspect_schema(
            &self,
            _provider_type: ProviderType,
            _db_path: String,
        ) -> Result<Vec<TableSchema>, String> {
            Ok(vec![TableSchema {
                name: "users".to_string(),
                columns: vec![ColumnSchema {
                    name: "id".to_string(),
                    data_type: "INTEGER".to_string(),
                    primary_key: false,
                }],
            }])
        }
    }

    #[tokio::test]
    async fn environment_service_inspects_schema() {
        let repo = Arc::new(MockEnvironmentRepository::default());
        let inspector = Arc::new(MockInspector);
        let service = EnvironmentService::with_inspector(repo, inspector);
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
        let service = EnvironmentService::new(repo);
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
