//! Environment application port and repository boundaries.

use serde::Deserialize;
use uuid::Uuid;

pub use crate::domain::environments::{
    ColumnSchema, DataEnvironment, ProviderType, TableSchema,
};

// Transitional type aliases for backwards compatibility
pub type DataEnvironmentRecord = DataEnvironment;
pub type ColumnSchemaRecord = ColumnSchema;
pub type TableSchemaRecord = TableSchema;

#[derive(Debug, Clone, Deserialize)]
pub struct CreateEnvironmentInput {
    pub name: String,
    pub provider_type: String,
    pub config: Option<serde_json::Value>,
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait EnvironmentRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<DataEnvironment>, String>;
    async fn find(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Option<DataEnvironment>, String>;
    async fn create(
        &self,
        workspace_id: Uuid,
        input: CreateEnvironmentInput,
    ) -> Result<DataEnvironment, String>;
    async fn update_config(
        &self,
        environment_id: Uuid,
        config: serde_json::Value,
    ) -> Result<DataEnvironment, String>;
    async fn delete(&self, environment_id: Uuid) -> Result<(), String>;
    async fn list_all(&self) -> Result<Vec<DataEnvironment>, String>;
    async fn workspace_ids(&self) -> Result<Vec<Uuid>, String>;
    async fn legacy_workspace_ids(&self) -> Result<Vec<Uuid>, String>;
    async fn delete_legacy(&self, workspace_id: Uuid) -> Result<u64, String>;
}

#[async_trait::async_trait]
pub trait EnvironmentSchemaInspector: Send + Sync {
    async fn inspect_schema(
        &self,
        provider_type: ProviderType,
        db_path: String,
    ) -> Result<Vec<TableSchema>, String>;
}

/// Creates provider-specific database files without leaking those mechanics
/// into persistence repositories.
#[async_trait::async_trait]
pub trait EnvironmentDatabaseProvisioner: Send + Sync {
    async fn provision(
        &self,
        environment_id: Uuid,
        provider: ProviderType,
    ) -> Result<String, String>;
}

#[cfg(test)]
mod tests {
    use super::{EnvironmentRepository, EnvironmentSchemaInspector};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_env_repo(_: Option<&dyn EnvironmentRepository>) {}
        fn accepts_inspector(_: Option<&dyn EnvironmentSchemaInspector>) {}
        accepts_env_repo(None);
        accepts_inspector(None);
    }
}
