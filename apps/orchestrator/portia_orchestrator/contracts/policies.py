"""Activity and workflow retry/timeout policies matching Rust workflows/mod.rs."""
from __future__ import annotations

from dataclasses import dataclass

from .identity import DurableTaskKind
from .queues import DBT_RUNNER_TASK_QUEUE

MAX_DISPATCH_ATTEMPTS = 10


@dataclass(frozen=True)
class RetryPolicySpec:
    initial_interval_seconds: int
    backoff_coefficient: float
    maximum_interval_seconds: int
    maximum_attempts: int


@dataclass(frozen=True)
class ActivityPolicySpec:
    name: str
    task_queue: str | None
    start_to_close_timeout_seconds: int
    heartbeat_timeout_seconds: int
    retry_policy: RetryPolicySpec
    runner_heartbeat_interval_seconds: int | None = None


@dataclass(frozen=True)
class WorkflowPolicySpec:
    task_kind: DurableTaskKind
    rust_workflow_name: str
    execution_timeout_seconds: int
    command_schema_version: int
    activities: tuple[ActivityPolicySpec, ...]


def _job_retry(maximum_attempts: int) -> RetryPolicySpec:
    return RetryPolicySpec(
        initial_interval_seconds=2,
        backoff_coefficient=2.0,
        maximum_interval_seconds=60,
        maximum_attempts=maximum_attempts,
    )


WORKFLOW_POLICIES: dict[DurableTaskKind, WorkflowPolicySpec] = {
    DurableTaskKind.KAGGLE_RAW_IMPORT: WorkflowPolicySpec(
        task_kind=DurableTaskKind.KAGGLE_RAW_IMPORT,
        rust_workflow_name="KaggleImportWorkflow",
        execution_timeout_seconds=7200,
        command_schema_version=1,
        activities=(
            ActivityPolicySpec(
                name="JobActivities::run_kaggle_import",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=15,
                retry_policy=_job_retry(3),
            ),
        ),
    ),
    DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT: WorkflowPolicySpec(
        task_kind=DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT,
        rust_workflow_name="GoogleDriveImportWorkflow",
        execution_timeout_seconds=7200,
        command_schema_version=1,
        activities=(
            ActivityPolicySpec(
                name="JobActivities::run_google_drive_import",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=15,
                retry_policy=_job_retry(3),
            ),
        ),
    ),
    DurableTaskKind.URL_RAW_IMPORT: WorkflowPolicySpec(
        task_kind=DurableTaskKind.URL_RAW_IMPORT,
        rust_workflow_name="UrlImportWorkflow",
        execution_timeout_seconds=7200,
        command_schema_version=1,
        activities=(
            ActivityPolicySpec(
                name="JobActivities::run_url_import",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=15,
                retry_policy=_job_retry(3),
                runner_heartbeat_interval_seconds=5,
            ),
            ActivityPolicySpec(
                name="JobActivities::finalize_failed_url_import",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=15,
                retry_policy=_job_retry(3),
            ),
        ),
    ),
    DurableTaskKind.LAKE_INGESTION: WorkflowPolicySpec(
        task_kind=DurableTaskKind.LAKE_INGESTION,
        rust_workflow_name="LakeIngestionWorkflow",
        execution_timeout_seconds=7200,
        command_schema_version=1,
        activities=(
            ActivityPolicySpec(
                name="JobActivities::run_lake_import",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=15,
                retry_policy=_job_retry(3),
            ),
        ),
    ),
    DurableTaskKind.DATASET_RECONCILIATION: WorkflowPolicySpec(
        task_kind=DurableTaskKind.DATASET_RECONCILIATION,
        rust_workflow_name="DatasetReconciliationWorkflow",
        execution_timeout_seconds=7200,
        command_schema_version=1,
        activities=(
            ActivityPolicySpec(
                name="JobActivities::run_dataset_reconciliation",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=15,
                retry_policy=_job_retry(3),
            ),
        ),
    ),
    DurableTaskKind.QUERY_EXECUTION: WorkflowPolicySpec(
        task_kind=DurableTaskKind.QUERY_EXECUTION,
        rust_workflow_name="QueryExecutionWorkflow",
        execution_timeout_seconds=3600,
        command_schema_version=1,
        activities=(
            ActivityPolicySpec(
                name="JobActivities::run_query_execution",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=10,
                retry_policy=_job_retry(2),
            ),
        ),
    ),
    DurableTaskKind.WORKSPACE_LAKE_REFRESH: WorkflowPolicySpec(
        task_kind=DurableTaskKind.WORKSPACE_LAKE_REFRESH,
        rust_workflow_name="WorkspaceLakeRefreshWorkflow",
        execution_timeout_seconds=7200,
        command_schema_version=1,
        activities=(
            ActivityPolicySpec(
                name="JobActivities::run_workspace_lake_refresh",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=15,
                retry_policy=_job_retry(3),
            ),
        ),
    ),
    DurableTaskKind.DBT_MATERIALIZATION: WorkflowPolicySpec(
        task_kind=DurableTaskKind.DBT_MATERIALIZATION,
        rust_workflow_name="DbtMaterializationWorkflow",
        execution_timeout_seconds=7200,
        command_schema_version=1,
        activities=(
            ActivityPolicySpec(
                name="JobActivities::prepare_dbt_materialization",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=1800,
                retry_policy=_job_retry(1),
            ),
            ActivityPolicySpec(
                name="portia.dbt.execute",
                task_queue=DBT_RUNNER_TASK_QUEUE,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=60,
                retry_policy=_job_retry(1),
                runner_heartbeat_interval_seconds=15,
            ),
            ActivityPolicySpec(
                name="JobActivities::promote_dbt_materialization",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=1800,
                retry_policy=_job_retry(1),
            ),
            ActivityPolicySpec(
                name="JobActivities::fail_dbt_materialization",
                task_queue=None,
                start_to_close_timeout_seconds=1800,
                heartbeat_timeout_seconds=1800,
                retry_policy=_job_retry(1),
            ),
        ),
    ),
}
