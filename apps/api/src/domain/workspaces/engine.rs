//! Query engine domain model.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Query engine attached to a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryEngine {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub engine_type: String, // 'DUCKDB'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl QueryEngine {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        name: &str,
        engine_type: &str,
        config: serde_json::Value,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        if id.is_nil() {
            return Err("Engine ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err("Engine name cannot be empty".to_string());
        }
        Ok(Self {
            id,
            workspace_id,
            name: trimmed_name.to_string(),
            engine_type: engine_type.trim().to_uppercase(),
            config,
            created_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_query_engine_creation() {
        let engine = QueryEngine::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            " DuckDB Engine ",
            "duckdb",
            serde_json::json!({}),
            Utc::now(),
        )
        .unwrap();

        assert_eq!(engine.name, "DuckDB Engine");
        assert_eq!(engine.engine_type, "DUCKDB");
    }
}
