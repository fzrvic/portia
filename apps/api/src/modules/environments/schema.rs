use super::model::{ProviderType, TableSchema};

#[async_trait::async_trait]
pub trait EnvironmentSchemaInspector: Send + Sync {
    async fn inspect_schema(
        &self,
        provider_type: ProviderType,
        db_path: String,
    ) -> Result<Vec<TableSchema>, String>;
}
