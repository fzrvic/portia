//! Data environment aggregate root entity.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::provider::{validate_environment_name, ProviderType};

/// DataEnvironment aggregate root entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataEnvironment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub provider_type: ProviderType,
    pub engine_type: String,   // 'DUCKDB_FILE', 'SQLITE_FILE'
    pub storage_type: String,  // 'BACKEND_FILE'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl DataEnvironment {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        name: &str,
        provider_type: ProviderType,
        config: Option<serde_json::Value>,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        if id.is_nil() {
            return Err("Environment ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        let valid_name = validate_environment_name(name)?;
        Ok(Self {
            id,
            workspace_id,
            name: valid_name,
            provider_type,
            engine_type: provider_type.default_engine_type().to_string(),
            storage_type: provider_type.default_storage_type().to_string(),
            config: config.unwrap_or_else(|| serde_json::json!({})),
            created_at,
        })
    }

    pub fn database_filename(&self) -> String {
        format!("{}{}", self.id, self.provider_type.default_file_extension())
    }

    pub fn is_duckdb(&self) -> bool {
        self.provider_type.is_duckdb()
    }

    pub fn is_sqlite(&self) -> bool {
        self.provider_type.is_sqlite()
    }

    pub fn update_config(&mut self, new_config: serde_json::Value) {
        self.config = new_config;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_data_environment_creation_and_filename() {
        let env_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let env = DataEnvironment::new(
            env_id,
            ws_id,
            " Analytics DuckDB ",
            ProviderType::DuckDb,
            None,
            Utc::now(),
        )
        .unwrap();

        assert_eq!(env.name, "Analytics DuckDB");
        assert_eq!(env.provider_type, ProviderType::DuckDb);
        assert_eq!(env.engine_type, "DUCKDB_FILE");
        assert_eq!(env.storage_type, "BACKEND_FILE");
        assert_eq!(env.database_filename(), format!("{env_id}.duckdb"));
        assert!(env.is_duckdb());
        assert!(!env.is_sqlite());

        let sqlite_id = Uuid::new_v4();
        let sqlite_env = DataEnvironment::new(
            sqlite_id,
            ws_id,
            "SQLite Env",
            ProviderType::Sqlite,
            None,
            Utc::now(),
        )
        .unwrap();
        assert_eq!(sqlite_env.database_filename(), format!("{sqlite_id}.db"));
        assert!(sqlite_env.is_sqlite());

        assert!(DataEnvironment::new(Uuid::nil(), ws_id, "Env", ProviderType::DuckDb, None, Utc::now()).is_err());
        assert!(DataEnvironment::new(env_id, Uuid::nil(), "Env", ProviderType::DuckDb, None, Utc::now()).is_err());
    }
}
