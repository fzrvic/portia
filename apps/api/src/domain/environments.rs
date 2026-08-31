//! Environment domain models and value objects.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Supported data environment engine/provider types.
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

pub use crate::domain::data_schema::RelationColumn as ColumnSchema;

/// Environment responses historically omit row counts. Keep that transport
/// view at the application boundary while sharing the domain column model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSchema {
    pub name: String,
    pub columns: Vec<ColumnSchema>,
}

/// Validate environment name.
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
            "duckdb".parse::<ProviderType>().unwrap(),
            ProviderType::DuckDb
        );
        assert_eq!(
            "SQLITE".parse::<ProviderType>().unwrap(),
            ProviderType::Sqlite
        );
        assert_eq!(
            "sqlite".parse::<ProviderType>().unwrap(),
            ProviderType::Sqlite
        );
        assert!("POSTGRES".parse::<ProviderType>().is_err());

        assert_eq!(ProviderType::DuckDb.as_str(), "DUCKDB");
        assert_eq!(ProviderType::DuckDb.default_file_extension(), ".duckdb");
        assert_eq!(ProviderType::Sqlite.as_str(), "SQLITE");
        assert_eq!(ProviderType::Sqlite.default_file_extension(), ".db");
    }

    #[test]
    fn environment_name_validation() {
        assert!(validate_environment_name("").is_err());
        assert!(validate_environment_name("   ").is_err());
        assert!(validate_environment_name(&"a".repeat(101)).is_err());
        assert_eq!(validate_environment_name(" staging ").unwrap(), "staging");
    }
}
