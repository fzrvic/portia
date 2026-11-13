//! dbt runner execution contract application port.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Immutable execution contract exchanged between the Rust workflow and the
/// isolated Python Temporal worker. Python never receives database credentials
/// and never changes materialization or Lake metadata.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_contract_serializes_for_a_non_rust_worker() {
        let request = DbtRunRequest {
            run_id: Uuid::nil(),
            workspace_id: Uuid::nil(),
            project_id: Uuid::nil(),
            revision_id: Uuid::nil(),
            model_id: Uuid::nil(),
            model_name: "orders".into(),
            test_definitions: serde_json::json!([]),
        };
        assert_eq!(
            serde_json::to_value(request).unwrap()["model_name"],
            "orders"
        );
    }
}
