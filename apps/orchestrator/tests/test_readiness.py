"""Unit tests for ReadinessState transitions and ProbeServer HTTP endpoints."""
from __future__ import annotations

import asyncio
import json
import unittest
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from prometheus_client import CollectorRegistry

from portia_orchestrator.readiness import ProbeServer, ReadinessState


def _http_get(url: str) -> tuple[int, str]:
    try:
        with urlopen(Request(url, method="GET"), timeout=5) as response:
            return response.status, response.read().decode("utf-8")
    except HTTPError as error:
        with error:
            return error.code, error.read().decode("utf-8")


class ReadinessAndProbeServerTests(unittest.IsolatedAsyncioTestCase):
    async def test_readiness_state_transitions_and_gauge(self) -> None:
        healthy = True

        async def check_temporal() -> bool:
            return healthy

        registry = CollectorRegistry()
        state = ReadinessState(
            task_queue="portia-jobs-py-v1",
            namespace="default",
            worker_identity="portia-orchestrator@test:1",
            registry=registry,
            health_check=check_temporal,
        )

        # starting -> not ready
        ready, payload = await state.check_ready()
        self.assertFalse(ready)
        self.assertEqual(payload["phase"], "starting")
        self.assertEqual(registry.get_sample_value("portia_orchestrator_worker_ready"), 0.0)

        # ready + healthy -> ready
        state.mark_ready()
        ready, payload = await state.check_ready()
        self.assertTrue(ready)
        self.assertEqual(payload["status"], "ready")
        self.assertEqual(registry.get_sample_value("portia_orchestrator_worker_ready"), 1.0)

        # ready + unhealthy Temporal -> not ready
        healthy = False
        ready, payload = await state.check_ready()
        self.assertFalse(ready)
        self.assertIn("unhealthy", payload["reason"])
        self.assertEqual(registry.get_sample_value("portia_orchestrator_worker_ready"), 0.0)

        # ready + exception -> not ready
        async def failing_check() -> bool:
            raise ConnectionError("temporal down")

        state.set_health_check(failing_check)
        ready, payload = await state.check_ready()
        self.assertFalse(ready)
        self.assertIn("temporal down", payload["reason"])
        self.assertEqual(registry.get_sample_value("portia_orchestrator_worker_ready"), 0.0)

        # draining -> not ready
        state.set_health_check(check_temporal)
        healthy = True
        state.mark_draining()
        ready, payload = await state.check_ready()
        self.assertFalse(ready)
        self.assertEqual(payload["phase"], "draining")

        # failed -> not ready
        state.mark_failed("fatal error")
        ready, payload = await state.check_ready()
        self.assertFalse(ready)
        self.assertEqual(payload["phase"], "failed")
        self.assertEqual(payload["reason"], "fatal error")

    async def test_probe_server_endpoints(self) -> None:
        state = ReadinessState(
            task_queue="portia-jobs-py-v1",
            namespace="default",
            worker_identity="portia-orchestrator@test:2",
        )
        server = ProbeServer(state, host="127.0.0.1", port=0)
        await server.start()
        try:
            base = f"http://127.0.0.1:{server.port}"

            status, body = await asyncio.to_thread(_http_get, f"{base}/healthz")
            self.assertEqual(status, 200)
            self.assertEqual(json.loads(body)["status"], "ok")

            status, body = await asyncio.to_thread(_http_get, f"{base}/readyz")
            self.assertEqual(status, 503)
            self.assertEqual(json.loads(body)["phase"], "starting")

            state.mark_ready()
            status, body = await asyncio.to_thread(_http_get, f"{base}/readyz")
            self.assertEqual(status, 200)
            ready_body = json.loads(body)
            self.assertEqual(ready_body["task_queue"], "portia-jobs-py-v1")
            self.assertEqual(ready_body["status"], "ready")

            status, body = await asyncio.to_thread(_http_get, f"{base}/metrics")
            self.assertEqual(status, 200)
            self.assertIn("portia_orchestrator_worker_ready 1.0", body)

            status, body = await asyncio.to_thread(_http_get, f"{base}/unknown")
            self.assertEqual(status, 404)
            self.assertEqual(json.loads(body)["error"], "not_found")
        finally:
            await server.close()


if __name__ == "__main__":
    unittest.main()
