"""Unit tests for OrchestratorConfig validation and structured JSON logging."""
from __future__ import annotations

import json
import logging
import unittest

from portia_orchestrator.config import OrchestratorConfig, normalize_temporal_address
from portia_orchestrator.contracts.queues import (
    DBT_RUNNER_TASK_QUEUE,
    PYTHON_TASK_QUEUE,
    RUST_TASK_QUEUE,
)
from portia_orchestrator.logging import JsonLogFormatter


class ConfigTests(unittest.TestCase):
    def test_defaults_isolate_python_queue(self) -> None:
        cfg = OrchestratorConfig.from_env({})
        self.assertEqual(cfg.temporal_address, "localhost:7233")
        self.assertEqual(cfg.temporal_namespace, "default")
        self.assertEqual(cfg.task_queue, PYTHON_TASK_QUEUE)
        self.assertEqual(cfg.health_port, 9101)
        self.assertTrue(cfg.worker_identity.startswith("portia-orchestrator@"))

    def test_strips_http_and_https_schemes(self) -> None:
        self.assertEqual(normalize_temporal_address("http://temporal:7233/"), "temporal:7233")
        self.assertEqual(normalize_temporal_address("https://temporal.internal:7233"), "temporal.internal:7233")

    def test_rejects_rust_and_dbt_queues(self) -> None:
        for forbidden in (RUST_TASK_QUEUE, DBT_RUNNER_TASK_QUEUE):
            with self.subTest(queue=forbidden):
                with self.assertRaisesRegex(ValueError, forbidden):
                    OrchestratorConfig(task_queue=forbidden)

    def test_rejects_invalid_ports_concurrency_timeouts_and_log_level(self) -> None:
        with self.assertRaises(ValueError):
            OrchestratorConfig(health_port=70000)
        with self.assertRaises(ValueError):
            OrchestratorConfig(health_port=-1)
        with self.assertRaises(ValueError):
            OrchestratorConfig(max_concurrent_activities=0)
        with self.assertRaises(ValueError):
            OrchestratorConfig(max_concurrent_workflow_tasks=0)
        with self.assertRaises(ValueError):
            OrchestratorConfig(graceful_shutdown_timeout_seconds=0)
        with self.assertRaises(ValueError):
            OrchestratorConfig(connect_retry_interval_seconds=-1)
        with self.assertRaises(ValueError):
            OrchestratorConfig(log_level="TRACE")
        with self.assertRaises(ValueError):
            OrchestratorConfig(temporal_address="http://")
        with self.assertRaises(ValueError):
            OrchestratorConfig(temporal_namespace="  ")


class JsonLogFormatterTests(unittest.TestCase):
    def test_formats_single_line_json_with_context_and_redaction(self) -> None:
        formatter = JsonLogFormatter(
            service="portia-orchestrator",
            default_context={
                "task_queue": PYTHON_TASK_QUEUE,
                "namespace": "default",
                "worker_identity": "portia-orchestrator@test:1",
            },
        )
        record = logging.LogRecord(
            name="portia_orchestrator.test",
            level=logging.INFO,
            pathname=__file__,
            lineno=10,
            msg="hello %s",
            args=("world",),
            exc_info=None,
        )
        record.event = "unit_test"
        record.api_token = "should-not-appear"
        record.nested = {"client_secret": "nope", "safe": "ok"}

        raw = formatter.format(record)
        self.assertNotIn("\n", raw)
        parsed = json.loads(raw)
        self.assertEqual(parsed["service"], "portia-orchestrator")
        self.assertEqual(parsed["message"], "hello world")
        self.assertEqual(parsed["task_queue"], PYTHON_TASK_QUEUE)
        self.assertEqual(parsed["event"], "unit_test")
        self.assertEqual(parsed["api_token"], "[REDACTED]")
        self.assertEqual(parsed["nested"], {"client_secret": "[REDACTED]", "safe": "ok"})
        self.assertTrue(parsed["timestamp"].endswith("Z"))

    def test_formats_exception_info(self) -> None:
        formatter = JsonLogFormatter()
        try:
            raise RuntimeError("boom")
        except RuntimeError:
            import sys

            exc_info = sys.exc_info()
        record = logging.LogRecord(
            name="test",
            level=logging.ERROR,
            pathname=__file__,
            lineno=1,
            msg="failed",
            args=(),
            exc_info=exc_info,
        )
        parsed = json.loads(formatter.format(record))
        self.assertIn("RuntimeError: boom", parsed["exception"])


if __name__ == "__main__":
    unittest.main()
