"""Unit tests for OrchestratorWorkerApp lifecycle transitions."""
from __future__ import annotations

import asyncio
import json
import unittest
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from prometheus_client import CollectorRegistry

from portia_orchestrator.config import OrchestratorConfig
from portia_orchestrator.worker import OrchestratorWorkerApp


def _http_get(url: str) -> tuple[int, str]:
    try:
        with urlopen(Request(url, method="GET"), timeout=5) as response:
            return response.status, response.read().decode("utf-8")
    except HTTPError as error:
        with error:
            return error.code, error.read().decode("utf-8")


class FakeWorker:
    def __init__(self, entered: asyncio.Event, exited: asyncio.Event) -> None:
        self._entered = entered
        self._exited = exited

    async def __aenter__(self) -> "FakeWorker":
        self._entered.set()
        return self

    async def __aexit__(self, *_args) -> None:
        self._exited.set()


class OrchestratorWorkerLifecycleTests(unittest.IsolatedAsyncioTestCase):
    async def test_startup_ready_drain_and_shutdown(self) -> None:
        connect_attempts = 0
        entered = asyncio.Event()
        exited = asyncio.Event()
        shutdown = asyncio.Event()

        async def flaky_connect(_cfg: OrchestratorConfig) -> object:
            nonlocal connect_attempts
            connect_attempts += 1
            if connect_attempts == 1:
                raise ConnectionError("temporal starting")
            return object()

        async def healthy(_client: object) -> bool:
            return True

        captured_queue = ""
        captured_activities = 0

        def make_worker(_client: object, cfg: OrchestratorConfig, activities: list) -> FakeWorker:
            nonlocal captured_queue, captured_activities
            captured_queue = cfg.task_queue
            captured_activities = len(activities)
            return FakeWorker(entered, exited)

        registry = CollectorRegistry()
        config = OrchestratorConfig(
            temporal_address="temporal:7233",
            task_queue="portia-jobs-py-v1",
            worker_identity="portia-orchestrator@lifecycle:1",
            health_host="127.0.0.1",
            health_port=0,
            connect_retry_interval_seconds=0.05,
        )
        app = OrchestratorWorkerApp(
            config,
            registry=registry,
            connect_fn=flaky_connect,
            worker_factory=make_worker,
            health_check_fn=healthy,
        )

        task = asyncio.create_task(app.run(shutdown))
        await asyncio.wait_for(entered.wait(), timeout=2.0)

        self.assertEqual(connect_attempts, 2)
        self.assertEqual(captured_queue, "portia-jobs-py-v1")
        self.assertEqual(captured_activities, 1)
        self.assertEqual(app.readiness.phase, "ready")

        status, body = await asyncio.to_thread(
            _http_get, f"http://127.0.0.1:{app.probe_server.port}/readyz"
        )
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(body)["status"], "ready")
        self.assertEqual(registry.get_sample_value("portia_orchestrator_worker_ready"), 1.0)

        shutdown.set()
        await asyncio.wait_for(task, timeout=2.0)
        self.assertTrue(exited.is_set())
        self.assertEqual(app.readiness.phase, "draining")
        self.assertEqual(registry.get_sample_value("portia_orchestrator_worker_ready"), 0.0)


if __name__ == "__main__":
    unittest.main()
