pub mod activities;
pub mod dataset_reconciliation;
pub mod dbt_materialization;
pub mod google_drive_import;
pub mod kaggle_import;
pub mod lake_ingestion;
pub mod query_execution;
pub mod url_import;
pub mod workflow_identity;
pub mod workspace_lake_refresh;

pub const JOB_TASK_QUEUE: &str = "portia-jobs";
pub const DBT_RUNNER_TASK_QUEUE: &str = "portia-dbt-runner";
const DBT_RUNNER_HEARTBEAT_SECONDS: u64 = 60;

use std::time::Duration;
use temporalio_common::protos::temporal::api::common::v1::RetryPolicy;
use temporalio_sdk::ActivityOptions;

pub fn job_activity_options(heartbeat_seconds: u64, maximum_attempts: i32) -> ActivityOptions {
    ActivityOptions::with_start_to_close_timeout(Duration::from_secs(30 * 60))
        .heartbeat_timeout(Duration::from_secs(heartbeat_seconds))
        .retry_policy(RetryPolicy {
            initial_interval: Some(prost_wkt_types::Duration {
                seconds: 2,
                nanos: 0,
            }),
            backoff_coefficient: 2.0,
            maximum_interval: Some(prost_wkt_types::Duration {
                seconds: 60,
                nanos: 0,
            }),
            maximum_attempts,
            non_retryable_error_types: Vec::new(),
        })
        .build()
}

/// dbt runs may legitimately use the configured 25 minute process budget.
/// They are non-idempotent once the runner has begun promotion, so Temporal
/// must not retry them as generic short jobs.
pub fn dbt_materialization_activity_options() -> ActivityOptions {
    job_activity_options(30 * 60, 1)
}

/// The external Python activity has the same non-retry policy as promotion,
/// but is explicitly routed to the runner worker pool.
pub fn dbt_runner_activity_options() -> ActivityOptions {
    // Python heartbeats every 15 seconds. A short timeout lets Temporal detect
    // a lost runner soon enough to fail the durable run without retrying a dbt
    // process that may already have produced an artifact.
    let mut options = job_activity_options(DBT_RUNNER_HEARTBEAT_SECONDS, 1);
    options.task_queue = Some(DBT_RUNNER_TASK_QUEUE.to_string());
    options
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::{
        dataset_reconciliation::DatasetReconciliationInput,
        dbt_materialization::DbtMaterializationInput, google_drive_import::GoogleDriveImportInput,
        kaggle_import::KaggleImportInput, lake_ingestion::LakeIngestionInput,
        query_execution::QueryExecutionInput, workspace_lake_refresh::WorkspaceLakeRefreshInput,
    };
    use std::time::Duration;
    use uuid::Uuid;

    #[test]
    fn dbt_activity_options_cover_the_runner_budget_without_retries() {
        let options = dbt_materialization_activity_options();

        assert_eq!(
            options.heartbeat_timeout,
            Some(Duration::from_secs(30 * 60))
        );
        assert_eq!(
            options.retry_policy.expect("retry policy").maximum_attempts,
            1
        );
    }

    #[test]
    fn external_runner_activity_uses_the_dedicated_queue() {
        let options = dbt_runner_activity_options();
        assert_eq!(options.task_queue.as_deref(), Some(DBT_RUNNER_TASK_QUEUE));
        assert_eq!(options.heartbeat_timeout, Some(Duration::from_secs(60)));
        assert_eq!(
            options.retry_policy.expect("retry policy").maximum_attempts,
            1
        );
    }

    #[test]
    fn job_activity_options_fixtures_and_retry_policies() {
        let default_import_options = job_activity_options(15, 3);
        assert_eq!(
            default_import_options.heartbeat_timeout,
            Some(Duration::from_secs(15))
        );
        let retry = default_import_options.retry_policy.expect("retry policy");
        assert_eq!(retry.maximum_attempts, 3);
        assert_eq!(retry.initial_interval.unwrap().seconds, 2);
        assert_eq!(retry.backoff_coefficient, 2.0);
        assert_eq!(retry.maximum_interval.unwrap().seconds, 60);
        assert_eq!(default_import_options.task_queue, None);

        let query_options = job_activity_options(10, 2);
        assert_eq!(
            query_options.heartbeat_timeout,
            Some(Duration::from_secs(10))
        );
        assert_eq!(
            query_options
                .retry_policy
                .expect("retry policy")
                .maximum_attempts,
            2
        );
    }

    #[test]
    fn workflow_and_activity_payload_fixtures_round_trip() {
        let ws_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap();
        let job_id = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap();

        // 1. Kaggle import
        let kaggle_in = KaggleImportInput {
            workspace_id: ws_id,
            job_id,
            dataset_ref: "owner/dataset".to_string(),
            file_name: "data.csv".to_string(),
            display_name: "Kaggle Dataset".to_string(),
            description: Some("desc".to_string()),
            source_metadata: serde_json::json!({"key": "val"}),
            max_bytes: 1048576,
        };
        let serialized = serde_json::to_string(&kaggle_in).unwrap();
        let deserialized: KaggleImportInput = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.job_id, job_id);

        // 2. Google Drive import
        let gdrive_in = GoogleDriveImportInput {
            workspace_id: ws_id,
            job_id,
            file_id: "gdrive-file-123".to_string(),
            file_name: "data.csv".to_string(),
            display_name: "Drive File".to_string(),
            description: None,
            source_metadata: serde_json::json!({"folder": "root"}),
            max_bytes: 2097152,
        };
        let serialized = serde_json::to_string(&gdrive_in).unwrap();
        let deserialized: GoogleDriveImportInput = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.file_id, "gdrive-file-123");

        // 3. Lake ingestion
        let lake_in = LakeIngestionInput::legacy(job_id, ws_id);
        let serialized = serde_json::to_string(&lake_in).unwrap();
        let deserialized: LakeIngestionInput = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.job_id, job_id);

        // 4. Dataset reconciliation
        let dataset_in = DatasetReconciliationInput::legacy(job_id, ws_id);
        let serialized = serde_json::to_string(&dataset_in).unwrap();
        let deserialized: DatasetReconciliationInput = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.job_id, job_id);

        // 5. Query execution
        let query_in = QueryExecutionInput {
            execution_id: job_id,
            workspace_id: ws_id,
            environment_provider: "duckdb".to_string(),
            environment_db_path: "/tmp/test.db".to_string(),
            sql_text: "SELECT 1".to_string(),
            purpose: "EDITOR".to_string(),
        };
        let serialized = serde_json::to_string(&query_in).unwrap();
        let deserialized: QueryExecutionInput = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.sql_text, "SELECT 1");

        // 6. Workspace lake refresh
        let refresh_in = WorkspaceLakeRefreshInput {
            job_id,
            workspace_id: ws_id,
            event_ids: vec![Uuid::new_v4()],
            scope: crate::datasets::materialization::scope::LakeRefreshScope::FullWorkspace,
        };
        let serialized = serde_json::to_string(&refresh_in).unwrap();
        let deserialized: WorkspaceLakeRefreshInput = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.job_id, job_id);
        assert_eq!(
            deserialized.scope,
            crate::datasets::materialization::scope::LakeRefreshScope::FullWorkspace
        );

        // 7. dbt materialization
        let dbt_in = DbtMaterializationInput::legacy(job_id);
        let serialized = serde_json::to_string(&dbt_in).unwrap();
        let deserialized: DbtMaterializationInput = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.run_id, job_id);
    }
}
