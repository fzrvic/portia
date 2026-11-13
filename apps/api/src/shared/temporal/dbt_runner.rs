pub use crate::modules::dbt::runner::DbtRunRequest;
pub use crate::modules::dbt::runner::DbtRunResult;

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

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
