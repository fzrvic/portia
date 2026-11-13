//! Environment models, value objects, and validation.

use std::{fmt, str::FromStr};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use crate::shared::schema::RelationColumn as ColumnSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ProviderType {
    DuckDb,
    Sqlite,
}

impl ProviderType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DuckDb => "DUCKDB",
            Self::Sqlite => "SQLITE",
        }
    }

    pub fn default_file_extension(&self) -> &'static str {
        match self {
            Self::DuckDb => ".duckdb",
            Self::Sqlite => ".db",
        }
    }

    pub fn default_engine_type(&self) -> &'static str {
        match self {
            Self::DuckDb => "DUCKDB_FILE",
            Self::Sqlite => "SQLITE_FILE",
        }
    }

    pub fn default_storage_type(&self) -> &'static str {
        "BACKEND_FILE"
    }

    pub fn is_duckdb(&self) -> bool {
        matches!(self, Self::DuckDb)
    }

    pub fn is_sqlite(&self) -> bool {
        matches!(self, Self::Sqlite)
    }
}

impl fmt::Display for ProviderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for ProviderType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "DUCKDB" => Ok(Self::DuckDb),
            "SQLITE" => Ok(Self::Sqlite),
            other => Err(format!("Unsupported provider type: '{other}'")),
        }
    }
}

pub fn validate_environment_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Environment name cannot be empty".to_string());
    }
    if trimmed.len() > 100 {
        return Err("Environment name must be 100 characters or shorter".to_string());
    }
    Ok(trimmed.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSchema {
    pub name: String,
    pub columns: Vec<ColumnSchema>,
}

impl TableSchema {
    pub fn new(name: &str, columns: Vec<ColumnSchema>) -> Result<Self, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Table name cannot be empty".to_string());
        }
        Ok(Self {
            name: trimmed.to_string(),
            columns,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataEnvironment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub provider_type: ProviderType,
    pub engine_type: String,
    pub storage_type: String,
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

#[derive(Debug, Clone, Deserialize)]
pub struct CreateEnvironmentInput {
    pub name: String,
    pub provider_type: String,
    pub config: Option<serde_json::Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_type_parsing_and_properties() {
        assert_eq!(
            "DUCKDB".parse::<ProviderType>().unwrap(),
            ProviderType::DuckDb
        );
        assert_eq!(
            "sqlite".parse::<ProviderType>().unwrap(),
            ProviderType::Sqlite
        );
        assert!("MYSQL".parse::<ProviderType>().is_err());

        assert_eq!(ProviderType::DuckDb.as_str(), "DUCKDB");
        assert_eq!(ProviderType::Sqlite.to_string(), "SQLITE");

        assert_eq!(ProviderType::DuckDb.default_file_extension(), ".duckdb");
        assert_eq!(ProviderType::Sqlite.default_file_extension(), ".db");

        assert!(ProviderType::DuckDb.is_duckdb());
        assert!(!ProviderType::DuckDb.is_sqlite());
        assert!(ProviderType::Sqlite.is_sqlite());
        assert!(!ProviderType::Sqlite.is_duckdb());
    }

    #[test]
    fn validates_environment_name_invariants() {
        assert!(validate_environment_name("").is_err());
        assert!(validate_environment_name("   ").is_err());
        assert!(validate_environment_name(&"a".repeat(101)).is_err());
        assert_eq!(
            validate_environment_name(" dev-duckdb ").unwrap(),
            "dev-duckdb"
        );
    }

    #[test]
    fn test_table_schema_creation() {
        let schema = TableSchema::new("users", vec![]).unwrap();
        assert_eq!(schema.name, "users");
        assert!(TableSchema::new("", vec![]).is_err());
    }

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
