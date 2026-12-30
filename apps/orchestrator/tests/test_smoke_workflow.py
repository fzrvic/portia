"""Unit and saved-history replay tests for OrchestratorSmokeWorkflow and SmokeActivities."""
from __future__ import annotations

import asyncio
import json
import unittest
from pathlib import Path

from prometheus_client import CollectorRegistry
from temporalio.client import WorkflowHistory
from temporalio.exceptions import ApplicationError
from temporalio.worker import Replayer

from portia_orchestrator.activities import SmokeActivities, SmokeMetrics
from portia_orchestrator.contracts.smoke import SmokeEchoInput
from portia_orchestrator.workflows import OrchestratorSmokeWorkflow

HISTORY_FIXTURE = Path(__file__).resolve().parent / "fixtures" / "smoke_workflow_history.json"


class SmokeActivityTests(unittest.IsolatedAsyncioTestCase):
    async def test_echo_succeeds_heartbeats_and_records_metric(self) -> None:
        heartbeats: list[dict] = []
        registry = CollectorRegistry()
        metrics = SmokeMetrics(registry)
        activities = SmokeActivities(
            worker_identity="portia-orchestrator@unit:1",
            task_queue="portia-jobs-py-v1",
            metrics=metrics,
            heartbeat_fn=lambda detail: heartbeats.append(detail),
        )
        result = await activities.echo(SmokeEchoInput(workflow_id="smoke-1", message="ping"))
        self.assertEqual(result.echoed_message, "ping")
        self.assertEqual(result.worker_identity, "portia-orchestrator@unit:1")
        self.assertEqual(result.task_queue, "portia-jobs-py-v1")
        self.assertEqual(heartbeats, [{"workflow_id": "smoke-1"}])
        self.assertEqual(
            registry.get_sample_value(
                "portia_orchestrator_smoke_activities_total",
                {"outcome": "completed"},
            ),
            1.0,
        )

    async def test_echo_rejects_empty_message_non_retryably(self) -> None:
        registry = CollectorRegistry()
        metrics = SmokeMetrics(registry)
        activities = SmokeActivities(
            worker_identity="portia-orchestrator@unit:1",
            task_queue="portia-jobs-py-v1",
            metrics=metrics,
            heartbeat_fn=lambda _detail: None,
        )
        with self.assertRaises(ApplicationError) as raised:
            await activities.echo(SmokeEchoInput(workflow_id="smoke-empty", message="   "))
        self.assertTrue(raised.exception.non_retryable)
        self.assertEqual(
            registry.get_sample_value(
                "portia_orchestrator_smoke_activities_total",
                {"outcome": "failed"},
            ),
            1.0,
        )

    async def test_echo_records_cancellation_metric(self) -> None:
        def cancel_heartbeat(_detail: dict) -> None:
            raise asyncio.CancelledError()

        registry = CollectorRegistry()
        metrics = SmokeMetrics(registry)
        activities = SmokeActivities(
            worker_identity="portia-orchestrator@unit:1",
            task_queue="portia-jobs-py-v1",
            metrics=metrics,
            heartbeat_fn=cancel_heartbeat,
        )
        with self.assertRaises(asyncio.CancelledError):
            await activities.echo(SmokeEchoInput(workflow_id="smoke-cancel", message="hello"))
        self.assertEqual(
            registry.get_sample_value(
                "portia_orchestrator_smoke_activities_total",
                {"outcome": "cancelled"},
            ),
            1.0,
        )


class SmokeWorkflowReplayTests(unittest.IsolatedAsyncioTestCase):
    async def test_replays_saved_history_fixture_deterministically(self) -> None:
        self.assertTrue(HISTORY_FIXTURE.is_file(), f"Missing fixture {HISTORY_FIXTURE}")
        raw_history = HISTORY_FIXTURE.read_text(encoding="utf-8")
        # Ensure fixture is valid JSON before replaying.
        json.loads(raw_history)
        history = WorkflowHistory.from_json("orchestrator-smoke-fixture", raw_history)
        replayer = Replayer(workflows=[OrchestratorSmokeWorkflow])
        await replayer.replay_workflow(history)


if __name__ == "__main__":
    unittest.main()
