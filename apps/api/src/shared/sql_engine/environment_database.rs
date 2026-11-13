use uuid::Uuid;

use crate::{
    modules::environments::{EnvironmentDatabaseProvisioner, ProviderType},
};

#[derive(Debug, Default, Clone, Copy)]
pub struct DuckDbEnvironmentDatabaseProvisioner;

#[async_trait::async_trait]
impl EnvironmentDatabaseProvisioner for DuckDbEnvironmentDatabaseProvisioner {
    async fn provision(
        &self,
        environment_id: Uuid,
        provider: ProviderType,
    ) -> Result<String, String> {
        tokio::task::spawn_blocking(move || {
            super::reconciliation::provision_empty_environment(environment_id, provider.as_str())
        })
        .await
        .map_err(|error| error.to_string())?
    }
}
