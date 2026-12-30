"""Deterministic smoke workflow used to verify Python worker isolation and replay."""
from __future__ import annotations

from datetime import timedelta

from temporalio import workflow
from temporalio.common import RetryPolicy

with workflow.unsafe.imports_passed_through():
    from ..contracts.smoke import (
        SMOKE_ECHO_ACTIVITY_NAME,
        SMOKE_WORKFLOW_NAME,
        SmokeEchoInput,
        SmokeEchoOutput,
        SmokeWorkflowInput,
        SmokeWorkflowOutput,
    )


@workflow.defn(name=SMOKE_WORKFLOW_NAME)
class OrchestratorSmokeWorkflow:
    @workflow.run
    async def run(self, payload: SmokeWorkflowInput) -> SmokeWorkflowOutput:
        info = workflow.info()
        echo_result = await workflow.execute_activity(
            SMOKE_ECHO_ACTIVITY_NAME,
            SmokeEchoInput(workflow_id=info.workflow_id, message=payload.message),
            result_type=SmokeEchoOutput,
            start_to_close_timeout=timedelta(seconds=30),
            heartbeat_timeout=timedelta(seconds=10),
            retry_policy=RetryPolicy(
                initial_interval=timedelta(seconds=1),
                backoff_coefficient=2.0,
                maximum_interval=timedelta(seconds=10),
                maximum_attempts=2,
            ),
        )
        return SmokeWorkflowOutput(
            workflow_id=info.workflow_id,
            task_queue=info.task_queue,
            message=payload.message,
            echoed_message=echo_result.echoed_message,
            worker_identity=echo_result.worker_identity,
            completed_at=workflow.now().isoformat(),
        )
