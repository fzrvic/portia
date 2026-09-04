import asyncio
import sys
import types
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))


class FakeMetric:
    def __init__(self, *_args, **_kwargs):
        self.events = []
        self.label = None

    def labels(self, label):
        child = FakeMetric()
        child.events = self.events
        child.label = label
        return child

    def inc(self):
        self.events.append(("inc", self.label))

    def dec(self):
        self.events.append(("dec", self.label))

    def observe(self, value):
        self.events.append(("observe", self.label, value))


class FakeApplicationError(Exception):
    def __init__(self, message, *, non_retryable=False):
        super().__init__(message)
        self.non_retryable = non_retryable


heartbeat_events = []


def activity_definition(*, name):
    def decorate(function):
        function.activity_name = name
        return function

    return decorate


activity = types.SimpleNamespace(
    defn=activity_definition,
    heartbeat=lambda detail: heartbeat_events.append(detail),
)
prometheus = types.ModuleType("prometheus_client")
prometheus.Counter = FakeMetric
prometheus.Gauge = FakeMetric
prometheus.Histogram = FakeMetric
prometheus.start_http_server = lambda _port: None
temporalio = types.ModuleType("temporalio")
temporalio.activity = activity
temporal_client = types.ModuleType("temporalio.client")
temporal_client.Client = object
temporal_exceptions = types.ModuleType("temporalio.exceptions")
temporal_exceptions.ApplicationError = FakeApplicationError
temporal_worker_module = types.ModuleType("temporalio.worker")
temporal_worker_module.Worker = object
sys.modules.setdefault("prometheus_client", prometheus)
sys.modules.setdefault("temporalio", temporalio)
sys.modules.setdefault("temporalio.client", temporal_client)
sys.modules.setdefault("temporalio.exceptions", temporal_exceptions)
sys.modules.setdefault("temporalio.worker", temporal_worker_module)

import temporal_worker
from runner_contracts import RunnerExecutionError


PAYLOAD = {
    "run_id": "34e3ff74-04e5-4ab4-b920-60ccebc28c70",
    "workspace_id": "34e3ff74-04e5-4ab4-b920-60ccebc28c70",
    "project_id": "34e3ff74-04e5-4ab4-b920-60ccebc28c70",
    "revision_id": "34e3ff74-04e5-4ab4-b920-60ccebc28c70",
    "model_id": "34e3ff74-04e5-4ab4-b920-60ccebc28c70",
    "model_name": "orders",
    "test_definitions": [],
}


class TemporalActivityAdapterTests(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        heartbeat_events.clear()
        temporal_worker.MATERIALIZATIONS.events.clear()
        temporal_worker.EXECUTION_SECONDS.events.clear()
        temporal_worker.ACTIVE_SLOTS.events.clear()

    async def test_completed_execution_returns_result_and_stops_heartbeat(self):
        async def execute(request):
            self.assertEqual(request.model_name, "orders")
            await asyncio.sleep(0)
            return {"relation_name": "orders"}

        result = await temporal_worker._execute_dbt(PAYLOAD, execute)
        self.assertEqual(result, {"relation_name": "orders"})
        self.assertIn(("inc", "completed"), temporal_worker.MATERIALIZATIONS.events)
        self.assertEqual(
            temporal_worker.ACTIVE_SLOTS.events,
            [("inc", None), ("dec", None)],
        )
        heartbeat_count = len(heartbeat_events)
        await asyncio.sleep(0)
        self.assertEqual(len(heartbeat_events), heartbeat_count)

    async def test_safe_execution_failure_is_non_retryable(self):
        async def execute(_request):
            raise RunnerExecutionError("safe failure")

        with self.assertRaises(FakeApplicationError) as raised:
            await temporal_worker._execute_dbt(PAYLOAD, execute)
        self.assertTrue(raised.exception.non_retryable)
        self.assertEqual(str(raised.exception), "safe failure")
        self.assertIn(("inc", "failed"), temporal_worker.MATERIALIZATIONS.events)

    async def test_unexpected_failure_propagates(self):
        async def execute(_request):
            raise RuntimeError("unexpected")

        with self.assertRaisesRegex(RuntimeError, "unexpected"):
            await temporal_worker._execute_dbt(PAYLOAD, execute)
        self.assertIn(("inc", "failed"), temporal_worker.MATERIALIZATIONS.events)

    async def test_cancellation_propagates_and_stops_heartbeat(self):
        async def execute(_request):
            raise asyncio.CancelledError

        with self.assertRaises(asyncio.CancelledError):
            await temporal_worker._execute_dbt(PAYLOAD, execute)
        self.assertIn(("inc", "cancelled"), temporal_worker.MATERIALIZATIONS.events)
        self.assertEqual(temporal_worker.ACTIVE_SLOTS.events[-1], ("dec", None))


if __name__ == "__main__":
    unittest.main()
