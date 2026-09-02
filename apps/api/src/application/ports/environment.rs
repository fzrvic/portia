//! Environment application port.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataEnvironmentRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub provider_type: String, // 'DUCKDB', 'SQLITE'
    pub engine_type: String,   // 'DUCKDB_FILE', 'SQLITE_FILE'
    pub storage_type: String,  // 'BACKEND_FILE'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl DataEnvironmentRecord {
    pub fn provider_type(&self) -> Result<crate::domain::environments::ProviderType, String> {
        self.provider_type.parse()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateEnvironmentInput {
    pub name: String,
    pub provider_type: String,
    pub config: Option<serde_json::Value>,
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait EnvironmentRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<DataEnvironmentRecord>, String>;
    async fn find(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Option<DataEnvironmentRecord>, String>;
    async fn create(
        &self,
        workspace_id: Uuid,
        input: CreateEnvironmentInput,
    ) -> Result<DataEnvironmentRecord, String>;
    async fn update_config(
        &self,
        environment_id: Uuid,
        config: serde_json::Value,
    ) -> Result<DataEnvironmentRecord, String>;
    async fn delete(&self, environment_id: Uuid) -> Result<(), String>;
    async fn list_all(&self) -> Result<Vec<DataEnvironmentRecord>, String>;
    async fn workspace_ids(&self) -> Result<Vec<Uuid>, String>;
    async fn legacy_workspace_ids(&self) -> Result<Vec<Uuid>, String>;
    async fn delete_legacy(&self, workspace_id: Uuid) -> Result<u64, String>;
}

pub type ColumnSchemaRecord = crate::domain::environments::ColumnSchema;
pub type TableSchemaRecord = crate::domain::environments::TableSchema;

#[async_trait::async_trait]
pub trait EnvironmentSchemaInspector: Send + Sync {
    async fn inspect_schema(
        &self,
        provider_type: crate::domain::environments::ProviderType,
        db_path: String,
    ) -> Result<Vec<TableSchemaRecord>, String>;
}

/// Creates provider-specific database files without leaking those mechanics
/// into persistence repositories.
#[async_trait::async_trait]
pub trait EnvironmentDatabaseProvisioner: Send + Sync {
    async fn provision(
        &self,
        environment_id: Uuid,
        provider: crate::domain::environments::ProviderType,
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
