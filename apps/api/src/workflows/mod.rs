pub mod activities;
pub mod dataset_reconciliation;
pub mod dbt_materialization;
pub mod google_drive_import;
pub mod kaggle_import;
pub mod lake_ingestion;
pub mod query_execution;
pub mod workspace_lake_refresh;

pub const JOB_TASK_QUEUE: &str = "learnsql-jobs";
pub const DBT_RUNNER_TASK_QUEUE: &str = "learnsql-dbt-runner";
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
    use super::{
        dbt_materialization_activity_options, dbt_runner_activity_options, DBT_RUNNER_TASK_QUEUE,
    };
    use std::time::Duration;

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
}
