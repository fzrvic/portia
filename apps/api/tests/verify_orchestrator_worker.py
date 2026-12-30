#!/usr/bin/env python3
"""Compose smoke verifier for the isolated Python Temporal orchestrator worker."""
from __future__ import annotations

import json
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[3]
try:
    from integration_support import ApiIntegrationTestCase
except ImportError:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from integration_support import ApiIntegrationTestCase

PYTHON_QUEUE = "portia-jobs-py-v1"
RUST_QUEUE = "portia-jobs"
DBT_QUEUE = "portia-dbt-runner"


class OrchestratorWorkerTests(ApiIntegrationTestCase):
    def _exec_orchestrator_python(self, code: str) -> str:
        return self.compose("exec", "-T", "orchestrator", "python", "-c", code)

    def _poll_readyz(self, timeout_seconds: float = 60.0) -> dict[str, Any]:
        deadline = time.monotonic() + timeout_seconds
        last_error = ""
        probe_script = (
            "import json, urllib.request; "
            "r = urllib.request.urlopen('http://127.0.0.1:9101/readyz', timeout=2); "
            "print(r.read().decode())"
        )
        while time.monotonic() < deadline:
            try:
                raw = self._exec_orchestrator_python(probe_script)
                data = json.loads(raw)
                if data.get("status") == "ready":
                    return data
                last_error = str(data)
            except AssertionError as error:
                last_error = str(error)
            time.sleep(1.0)
        self.fail(f"orchestrator /readyz did not become ready within {timeout_seconds}s: {last_error}")

    def _poller_identities(self, queue: str, queue_type: str) -> list[str]:
        raw = self.compose(
            "exec",
            "-T",
            "temporal",
            "temporal",
            "--address",
            "temporal:7233",
            "task-queue",
            "describe",
            "--task-queue",
            queue,
            "--task-queue-type",
            queue_type,
            "--output",
            "json",
        )
        data = json.loads(raw)
        pollers = data.get("pollers") or []
        return [p.get("identity", "") for p in pollers]

    def test_orchestrator_readiness_logs_isolation_smoke_and_replay(self) -> None:
        # 1. Health, readiness, and Prometheus metrics
        health = json.loads(
            self._exec_orchestrator_python(
                "import urllib.request; print(urllib.request.urlopen('http://127.0.0.1:9101/healthz', timeout=2).read().decode())"
            )
        )
        self.assertEqual(health.get("status"), "ok")
        self.assertEqual(health.get("service"), "portia-orchestrator")

        ready = self._poll_readyz()
        self.assertEqual(ready.get("task_queue"), PYTHON_QUEUE)
        self.assertEqual(ready.get("namespace"), "default")

        metrics_text = self._exec_orchestrator_python(
            "import urllib.request; print(urllib.request.urlopen('http://127.0.0.1:9101/metrics', timeout=2).read().decode())"
        )
        self.assertIn("portia_orchestrator_worker_ready 1.0", metrics_text)

        # 2. Structured JSON logs
        raw_logs = self.compose("logs", "--no-log-prefix", "orchestrator")
        json_entries: list[dict[str, Any]] = []
        for line in raw_logs.splitlines():
            line = line.strip()
            if not line:
                continue
            entry = json.loads(line)
            self.assertEqual(entry.get("service"), "portia-orchestrator")
            self.assertEqual(entry.get("task_queue"), PYTHON_QUEUE)
            json_entries.append(entry)
        self.assertTrue(json_entries, "orchestrator emitted no structured JSON logs")

        # 3. Queue isolation on Temporal
        for queue_type in ("workflow", "activity"):
            py_pollers = self._poller_identities(PYTHON_QUEUE, queue_type)
            self.assertTrue(py_pollers, f"No {queue_type} pollers on {PYTHON_QUEUE}")
            for identity in py_pollers:
                self.assertTrue(
                    identity.startswith("portia-orchestrator"),
                    f"Unexpected {queue_type} poller on {PYTHON_QUEUE}: {identity!r}",
                )

            rust_pollers = self._poller_identities(RUST_QUEUE, queue_type)
            self.assertTrue(rust_pollers, f"No {queue_type} pollers on {RUST_QUEUE}")
            self.assertTrue(
                any(identity.startswith("portia-worker") for identity in rust_pollers),
                f"Expected portia-worker {queue_type} poller on {RUST_QUEUE}, got {rust_pollers}",
            )
            for identity in rust_pollers:
                self.assertFalse(
                    identity.startswith("portia-orchestrator"),
                    f"Orchestrator must not poll {RUST_QUEUE}: {identity!r}",
                )

        dbt_activity_pollers = self._poller_identities(DBT_QUEUE, "activity")
        for identity in dbt_activity_pollers:
            self.assertFalse(
                identity.startswith("portia-orchestrator"),
                f"Orchestrator must not poll {DBT_QUEUE}: {identity!r}",
            )

        # 4. Run smoke workflow and capture history JSON
        nonce = str(time.time_ns())
        workflow_id = f"orchestrator-smoke-{nonce}"
        container_history = f"/tmp/smoke_history_{nonce}.json"
        run_out = self.compose(
            "exec",
            "-T",
            "orchestrator",
            "python",
            "-m",
            "portia_orchestrator.smoke_cli",
            "run",
            "--workflow-id",
            workflow_id,
            "--message",
            "compose-smoke",
            "--history-out",
            container_history,
        )
        run_summary = json.loads(run_out)
        self.assertEqual(run_summary["status"], "completed")
        self.assertEqual(run_summary["task_queue"], PYTHON_QUEUE)
        self.assertEqual(run_summary["result"]["echoed_message"], "compose-smoke")
        self.assertTrue(
            run_summary["result"]["worker_identity"].startswith("portia-orchestrator")
        )

        history_json = self.compose("exec", "-T", "orchestrator", "cat", container_history)
        with tempfile.NamedTemporaryFile("w", suffix=".json", encoding="utf-8") as tmp:
            tmp.write(history_json)
            tmp.flush()
            saved_history = Path(tmp.name).read_text(encoding="utf-8")

        # 5. Restart orchestrator and replay the saved history
        self.compose("restart", "orchestrator")
        self._poll_readyz()

        replay_out = self.compose(
            "exec",
            "-T",
            "orchestrator",
            "python",
            "-m",
            "portia_orchestrator.smoke_cli",
            "replay",
            "--workflow-id",
            workflow_id,
            "--history-in",
            "-",
            input=saved_history,
        )
        replay_summary = json.loads(replay_out)
        self.assertEqual(replay_summary["status"], "replayed")
        self.assertEqual(replay_summary["workflow_id"], workflow_id)

        # 6. Verify active polling works after restart
        workflow_id_after = f"orchestrator-smoke-after-restart-{nonce}"
        post_restart_out = self.compose(
            "exec",
            "-T",
            "orchestrator",
            "python",
            "-m",
            "portia_orchestrator.smoke_cli",
            "run",
            "--workflow-id",
            workflow_id_after,
            "--message",
            "post-restart",
        )
        post_summary = json.loads(post_restart_out)
        self.assertEqual(post_summary["status"], "completed")
        self.assertEqual(post_summary["result"]["echoed_message"], "post-restart")


if __name__ == "__main__":
    import unittest

    unittest.main()
