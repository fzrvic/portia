"""Query lifecycle orchestration. Query data and outcomes live in Portia."""
from __future__ import annotations

from datetime import timedelta
from typing import Any

from temporalio import workflow
from temporalio.common import RetryPolicy

from ..contracts.identity import DurableTaskKind
from ..contracts.policies import WORKFLOW_POLICIES

_POLICY = WORKFLOW_POLICIES[DurableTaskKind.QUERY_EXECUTION]
_ACTIVITY = _POLICY.activities[0]


@workflow.defn(name=_POLICY.rust_workflow_name)
class QueryExecutionWorkflow:
    @workflow.run
    async def run(self, command: dict[str, Any]) -> None:
        retry = _ACTIVITY.retry_policy
        await workflow.execute_activity(
            "portia.query.execute_durable",
            command,
            start_to_close_timeout=timedelta(seconds=_ACTIVITY.start_to_close_timeout_seconds),
            heartbeat_timeout=timedelta(seconds=_ACTIVITY.heartbeat_timeout_seconds),
            retry_policy=RetryPolicy(
                initial_interval=timedelta(seconds=retry.initial_interval_seconds),
                maximum_interval=timedelta(seconds=retry.maximum_interval_seconds),
                backoff_coefficient=retry.backoff_coefficient,
                maximum_attempts=retry.maximum_attempts,
            ),
            cancellation_type=workflow.ActivityCancellationType.WAIT_CANCELLATION_COMPLETED,
        )
