import asyncio
import json
import sys
import tempfile
import unittest
from contextlib import contextmanager
from pathlib import Path
from uuid import UUID

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from runner_contracts import RunRequest, RunnerExecutionError
from runner_execution import DbtRunExecutor
from runner_ports import ProcessResult, PublishedArtifacts


RUN_ID = UUID("34e3ff74-04e5-4ab4-b920-60ccebc28c70")


def request() -> RunRequest:
    return RunRequest(
        RUN_ID,
        RUN_ID,
        RUN_ID,
        RUN_ID,
        RUN_ID,
        "orders",
        [{"type": "not_null", "column": "id"}],
    )


class FakeWorktreeFactory:
    def __init__(self, events):
        self.events = events
        self.closed = False

    @contextmanager
    def create(self):
        with tempfile.TemporaryDirectory() as directory:
            self.events.append("worktree-open")
            try:
                yield Path(directory)
            finally:
                self.closed = True
                self.events.append("worktree-close")


class FakeHydrator:
    def __init__(self, events, error=None):
        self.events = events
        self.error = error

    def hydrate(self, _request, worktree):
        self.events.append("hydrate")
        if self.error:
            raise self.error
        (worktree / "models").mkdir()


class FakeStager:
    def __init__(self, events, error=None):
        self.events = events
        self.error = error

    def stage(self, _workspace_id, target_database, _worktree):
        self.events.append("stage")
        if self.error:
            raise self.error
        target_database.write_text("database")
        return ["source_orders"]


class FakeProcessRunner:
    def __init__(self, events, mode="success"):
        self.events = events
        self.mode = mode
        self.command = None

    async def run(self, command):
        self.events.append("process")
        self.command = command
        if self.mode == "cancelled":
            raise asyncio.CancelledError
        artifacts = Path(command[command.index("--target-path") + 1])
        if self.mode != "missing":
            artifacts.mkdir()
            if self.mode == "malformed":
                (artifacts / "manifest.json").write_text("{")
                (artifacts / "run_results.json").write_text("{}")
            else:
                model_name = "other" if self.mode == "mismatched" else "orders"
                node = {
                    "resource_type": "model",
                    "name": model_name,
                    "alias": model_name,
                    "original_file_path": f"models/{model_name}.sql",
                    "unique_id": f"model.learnsql.{model_name}",
                }
                (artifacts / "manifest.json").write_text(
                    json.dumps({"nodes": {node["unique_id"]: node}})
                )
                (artifacts / "run_results.json").write_text(
                    json.dumps(
                        {
                            "results": [
                                {
                                    "unique_id": node["unique_id"],
                                    "status": "error"
                                    if self.mode == "failed-artifact"
                                    else "success",
                                }
                            ]
                        }
                    )
                )
        return ProcessResult(
            b"token=top-secret", b"", 1 if self.mode == "nonzero" else 0,
            self.mode == "timeout",
        )


class FakePublisher:
    def __init__(self, events, error=None):
        self.events = events
        self.error = error
        self.artifacts = None
        self.logs = None

    def publish(self, artifacts, workspace_id, run_id):
        self.events.append("publish")
        self.artifacts = artifacts
        self.logs = artifacts.logs.read_text()
        if self.error:
            raise self.error
        prefix = f"dbt/runs/{workspace_id}/{run_id}"
        return PublishedArtifacts(
            artifacts.relation_name,
            f"{prefix}/materialized.duckdb",
            f"{prefix}/manifest.json",
            f"{prefix}/run_results.json",
            f"{prefix}/logs.txt",
        )


def executor(*, hydrate_error=None, stage_error=None, process_mode="success", publish_error=None):
    events = []
    worktrees = FakeWorktreeFactory(events)
    publisher = FakePublisher(events, publish_error)
    service = DbtRunExecutor(
        FakeHydrator(events, hydrate_error),
        FakeStager(events, stage_error),
        FakeProcessRunner(events, process_mode),
        publisher,
        worktrees,
    )
    return service, events, worktrees, publisher


class DbtRunExecutorTests(unittest.IsolatedAsyncioTestCase):
    async def test_success_orders_collaborators_and_returns_the_stable_payload(self):
        service, events, worktrees, publisher = executor()
        result = await service.execute(request())
        self.assertEqual(
            events,
            ["worktree-open", "hydrate", "stage", "process", "publish", "worktree-close"],
        )
        self.assertEqual(result["relation_name"], "orders")
        self.assertTrue(result["target_database_path"].endswith("materialized.duckdb"))
        self.assertNotIn("top-secret", publisher.logs)
        self.assertIn("[REDACTED]", publisher.logs)
        self.assertTrue(worktrees.closed)

    async def test_hydration_and_staging_failures_stop_downstream_work(self):
        service, events, worktrees, _ = executor(
            hydrate_error=RunnerExecutionError("hydrate failed")
        )
        with self.assertRaisesRegex(RunnerExecutionError, "hydrate failed"):
            await service.execute(request())
        self.assertEqual(events, ["worktree-open", "hydrate", "worktree-close"])
        self.assertTrue(worktrees.closed)

        service, events, worktrees, _ = executor(
            stage_error=RunnerExecutionError("stage failed")
        )
        with self.assertRaisesRegex(RunnerExecutionError, "stage failed"):
            await service.execute(request())
        self.assertEqual(
            events, ["worktree-open", "hydrate", "stage", "worktree-close"]
        )
        self.assertTrue(worktrees.closed)

    async def test_process_and_artifact_failures_never_publish(self):
        cases = {
            "timeout": "timed out",
            "nonzero": "stdout:",
            "missing": "required artifacts",
            "malformed": "artifact validation failed",
            "failed-artifact": "artifact validation failed",
            "mismatched": "artifact validation failed",
        }
        for mode, message in cases.items():
            with self.subTest(mode=mode):
                service, events, worktrees, _ = executor(process_mode=mode)
                with self.assertRaisesRegex(RunnerExecutionError, message):
                    await service.execute(request())
                self.assertNotIn("publish", events)
                self.assertTrue(worktrees.closed)

    async def test_publication_failure_does_not_return_a_result_and_closes_worktree(self):
        service, events, worktrees, _ = executor(
            publish_error=RuntimeError("publication failed")
        )
        with self.assertRaisesRegex(RuntimeError, "publication failed"):
            await service.execute(request())
        self.assertIn("publish", events)
        self.assertTrue(worktrees.closed)

    async def test_cancellation_propagates_and_closes_worktree(self):
        service, events, worktrees, _ = executor(process_mode="cancelled")
        with self.assertRaises(asyncio.CancelledError):
            await service.execute(request())
        self.assertNotIn("publish", events)
        self.assertTrue(worktrees.closed)


if __name__ == "__main__":
    unittest.main()
