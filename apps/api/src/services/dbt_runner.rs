use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const DBT_RUNNER_PROTOCOL_VERSION: &str = "1";
const DBT_RUNNER_REQUEST_TIMEOUT: Duration = Duration::from_secs(26 * 60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbtRunRequest {
    pub run_id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    pub revision_id: Uuid,
    pub model_id: Uuid,
    pub model_name: String,
    pub test_definitions: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbtRunResult {
    pub relation_name: String,
    pub target_database_path: String,
    pub manifest_key: String,
    pub run_results_key: String,
    pub logs_key: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct DbtRunnerHealth {
    pub protocol_version: String,
    pub dbt_version: String,
    pub duckdb_version: String,
}

pub fn validate_health(health: &DbtRunnerHealth) -> Result<(), String> {
    if health.protocol_version == DBT_RUNNER_PROTOCOL_VERSION {
        Ok(())
    } else {
        Err(format!(
            "dbt runner protocol {} is incompatible with API protocol {}",
            health.protocol_version, DBT_RUNNER_PROTOCOL_VERSION
        ))
    }
}

#[async_trait]
pub trait DbtRunner: Send + Sync {
    async fn run(&self, request: DbtRunRequest) -> Result<DbtRunResult, String>;
}

#[derive(Clone)]
pub struct HttpDbtRunner {
    client: reqwest::Client,
    endpoint: String,
}

impl HttpDbtRunner {
    pub fn new(endpoint: String) -> Self {
        Self {
            client: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(DBT_RUNNER_REQUEST_TIMEOUT)
                .build()
                .expect("static dbt runner HTTP client configuration is valid"),
            endpoint,
        }
    }

    pub async fn check_health(&self) -> Result<DbtRunnerHealth, String> {
        let health: DbtRunnerHealth = self
            .client
            .get(format!(
                "{}/internal/dbt/health",
                self.endpoint.trim_end_matches('/')
            ))
            .send()
            .await
            .map_err(|error| error.to_string())?
            .error_for_status()
            .map_err(|error| error.to_string())?
            .json()
            .await
            .map_err(|error| error.to_string())?;
        validate_health(&health)?;
        Ok(health)
    }
}

#[async_trait]
impl DbtRunner for HttpDbtRunner {
    async fn run(&self, request: DbtRunRequest) -> Result<DbtRunResult, String> {
        self.client
            .post(format!(
                "{}/internal/dbt/runs",
                self.endpoint.trim_end_matches('/')
            ))
            .json(&request)
            .send()
            .await
            .map_err(|error| error.to_string())?
            .error_for_status()
            .map_err(|error| error.to_string())?
            .json()
            .await
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_an_incompatible_runner_protocol() {
        let health = DbtRunnerHealth {
            protocol_version: "999".to_string(),
            dbt_version: "1.9.0".to_string(),
            duckdb_version: "1.2.0".to_string(),
        };
        assert!(validate_health(&health).is_err());
    }
}
