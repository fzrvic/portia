"""Frozen dbt + Rust promotion acceptance tests. No system Python, Docker or server."""
import argparse
import json
import os
from pathlib import Path
import sqlite3
from contextlib import closing
import tempfile
import time
import unittest
from desktop_support import EngineSession

LONG_SQL = "SELECT sum(sin(a.range) + cos(b.range)) AS total FROM range(1000000000) a, range(1000000000) b"


def process_running(pid):
    if os.name == "nt":
        import ctypes
        from ctypes import wintypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        kernel.OpenProcess.restype = wintypes.HANDLE
        kernel.GetExitCodeProcess.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
        kernel.CloseHandle.argtypes = [wintypes.HANDLE]
        handle = kernel.OpenProcess(0x1000, False, pid)
        if not handle:
            return False
        try:
            code = wintypes.DWORD()
            return bool(kernel.GetExitCodeProcess(handle, ctypes.byref(code))) and code.value == 259
        finally:
            kernel.CloseHandle(handle)
    try:
        os.kill(pid, 0)
        status = Path(f"/proc/{pid}/stat")
        if status.exists() and status.read_text().split()[2] == "Z":
            return False
        return True
    except (ProcessLookupError, FileNotFoundError):
        return False


class DbtTests(unittest.TestCase):
    engine = None
    runtime = None

    def setUp(self):
        directory = tempfile.TemporaryDirectory(prefix="portia dbt café ")
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.fixture = self.root / "sales.sqlite"
        with closing(sqlite3.connect(self.fixture)) as db, db:
            db.executescript("CREATE TABLE sales(id INTEGER,amount REAL); INSERT INTO sales VALUES(1,12.5),(2,7.5),(3,NULL);")

    def session(self):
        return EngineSession(self.engine, self.root / "runtime", self.runtime)

    def setup_project(self, engine):
        workspace = engine.call("create_workspace", name="Analytics")["id"]
        imported = engine.call("import_sqlite", workspace_id=workspace, source=str(self.fixture), table="sales")
        self.assertEqual(engine.wait_task(workspace, imported["id"])["status"], "COMPLETED")
        project = engine.call("create_dbt_project", workspace_id=workspace, name="Transformations")["id"]
        return workspace, project

    def save(self, engine, workspace, project, revision=None, name="totals", sql="SELECT cast(sum(amount) AS DOUBLE) total FROM main.sales", tests=None):
        return engine.call("save_dbt_model", workspace_id=workspace, project_id=project,
            expected_revision_id=revision["id"] if revision else None, name=name, sql=sql, tests=tests or [])

    def build(self, engine, workspace, revision, name="totals"):
        model = next(model for model in revision["models"] if model["name"] == name)
        return engine.call("build_dbt", workspace_id=workspace, project_id=revision["project_id"], revision_id=revision["id"], model_id=model["id"])

    def finish(self, engine, workspace, task):
        completed = engine.wait_task(workspace, task["id"], timeout=60)
        if completed["status"] == "FAILED" and completed["kind"] == "dbt_build":
            try:
                completed["runtime_diagnostics"] = engine.call("get_dbt_artifact", workspace_id=workspace, task_id=task["id"], kind="runtime_log")["content"][-8000:]
            except RuntimeError:
                pass
        return completed

    def query(self, engine, workspace, sql):
        task = engine.call("submit_query", workspace_id=workspace, sql=sql)
        result = self.finish(engine, workspace, task)
        self.assertEqual(result["status"], "COMPLETED", result)
        return result["result"]["rows"]

    def test_frozen_build_uses_immutable_revision_and_ref_graph_and_scoped_artifacts(self):
        with self.session() as engine:
            workspace, project = self.setup_project(engine)
            base = self.save(engine, workspace, project, name="base", sql="SELECT id,amount FROM {{ source('portia_lake','sales') }}", tests=[{"type":"not_null","column":"id"}])
            revision = self.save(engine, workspace, project, base, sql="SELECT cast(sum(amount) AS DOUBLE) total FROM {{ ref('base') }}; -- editor query")
            task = self.build(engine, workspace, revision)
            edited = self.save(engine, workspace, project, revision, sql="SELECT 999.0 AS total")
            done = self.finish(engine, workspace, task)
            self.assertEqual(done["status"], "COMPLETED", done)
            self.assertEqual(done["result"]["revision_id"], revision["id"])
            self.assertEqual(self.query(engine, workspace, "SELECT total FROM totals"), [{"total":20.0}])
            manifest = engine.call("get_dbt_artifact", workspace_id=workspace, task_id=task["id"], kind="manifest")
            self.assertIn('"model.portia_local.base"', manifest["content"])
            results = engine.call("get_dbt_artifact", workspace_id=workspace, task_id=task["id"], kind="run_results")
            self.assertFalse(results["truncated"])
            self.assertTrue(json.loads(results["content"])["results"])
            other = engine.call("create_workspace", name="Other")["id"]
            with self.assertRaisesRegex(RuntimeError, "not found"):
                engine.call("get_dbt_artifact", workspace_id=other, task_id=task["id"], kind="manifest")
            with self.assertRaisesRegex(RuntimeError, "not found"):
                engine.call("get_dbt_revision", workspace_id=other, project_id=project, revision_id=edited["id"])

    def test_failed_tests_and_relation_ownership_leave_prior_data_unchanged(self):
        with self.session() as engine:
            workspace, project = self.setup_project(engine)
            revision = self.save(engine, workspace, project)
            self.assertEqual(self.finish(engine, workspace, self.build(engine, workspace, revision))["status"], "COMPLETED")
            bad = self.save(engine, workspace, project, revision, sql="SELECT cast(NULL AS DOUBLE) AS total", tests=[{"type":"not_null","column":"total"}])
            failed = self.finish(engine, workspace, self.build(engine, workspace, bad))
            self.assertEqual(failed["status"], "FAILED", failed)
            log = engine.call("get_dbt_artifact", workspace_id=workspace, task_id=failed["id"], kind="runtime_log")
            self.assertIn("not_null", log["content"])
            self.assertEqual(self.query(engine, workspace, "SELECT total FROM totals"), [{"total":20.0}])
            collision = self.save(engine, workspace, project, bad, name="sales", sql="SELECT 999 AS id")
            failed = self.finish(engine, workspace, self.build(engine, workspace, collision, name="sales"))
            self.assertEqual(failed["status"], "FAILED", failed)
            self.assertIn("owned by an import", failed["error"])
            self.assertEqual(self.query(engine, workspace, "SELECT count(*) count FROM sales"), [{"count":3}])

    def test_incremental_build_seeds_prior_owned_output(self):
        config = "{{ config(materialized='incremental', incremental_strategy='delete+insert', unique_key='id') }} "
        with self.session() as engine:
            workspace, project = self.setup_project(engine)
            first = self.save(engine, workspace, project, name="orders", sql=config + "SELECT id,coalesce(amount,0) AS amount FROM main.sales")
            done = self.finish(engine, workspace, self.build(engine, workspace, first, name="orders"))
            self.assertEqual(done["status"], "COMPLETED", done)
            second = self.save(engine, workspace, project, first, name="orders", sql=config + "SELECT 1 AS id,100.0 AS amount")
            done = self.finish(engine, workspace, self.build(engine, workspace, second, name="orders"))
            self.assertEqual(done["status"], "COMPLETED", done)
            self.assertEqual(self.query(engine, workspace, "SELECT id,CAST(amount AS DOUBLE) amount FROM orders ORDER BY id"), [{"id":1,"amount":100.0},{"id":2,"amount":7.5},{"id":3,"amount":0.0}])

    def test_committed_receipt_reconciles_the_post_commit_crash_window(self):
        with self.session() as engine:
            workspace, project = self.setup_project(engine)
            revision = self.save(engine, workspace, project)
            done = self.finish(engine, workspace, self.build(engine, workspace, revision))
            self.assertEqual(done["status"], "COMPLETED", done)
        # Reproduce the durable state after DuckDB COMMIT and before the SQLite
        # completion update. No production fault-injection switch is required.
        with closing(sqlite3.connect(self.root / "runtime/metadata.sqlite")) as metadata, metadata:
            metadata.execute("UPDATE local_tasks SET status='PROCESSING',result=NULL,cancel_requested=1 WHERE id=?", (done["id"],))
        with self.session() as engine:
            reconciled = engine.call("get_task", workspace_id=workspace, task_id=done["id"])
            self.assertEqual(reconciled["status"], "COMPLETED", reconciled)
            self.assertEqual(reconciled["result"], done["result"])
            self.assertEqual(reconciled["attempts"], 1)
            self.assertEqual(self.query(engine, workspace, "SELECT count(*) count FROM _portia_local.dbt_promotions"), [{"count":1}])

    def start_long_build(self, engine):
        workspace, project = self.setup_project(engine)
        revision = self.save(engine, workspace, project, sql=LONG_SQL)
        task = self.build(engine, workspace, revision)
        pid_file = self.root / "runtime/workspaces" / workspace / "artifacts/dbt" / task["id"] / "runtime.pid"
        deadline = time.monotonic() + 30
        while not pid_file.exists():
            self.assertLess(time.monotonic(), deadline, "Bundled runtime never started")
            time.sleep(0.025)
        return workspace, task, int(pid_file.read_text())

    def assert_process_stopped(self, pid):
        deadline = time.monotonic() + 10
        while process_running(pid):
            self.assertLess(time.monotonic(), deadline, f"Orphaned bundled Python process {pid}")
            time.sleep(0.025)

    def test_cancellation_stops_bundled_python_before_promotion(self):
        with self.session() as engine:
            workspace, task, pid = self.start_long_build(engine)
            engine.call("cancel_task", workspace_id=workspace, task_id=task["id"])
            self.assertEqual(self.finish(engine, workspace, task)["status"], "CANCELLED")
            self.assert_process_stopped(pid)
            self.assertEqual(self.query(engine, workspace, "SELECT count(*) count FROM information_schema.tables WHERE table_name='totals'"), [{"count":0}])

    def test_engine_crash_closes_parent_pipe_and_does_not_replay_dbt(self):
        with self.session() as engine:
            workspace, task, pid = self.start_long_build(engine)
            engine.crash()
        self.assert_process_stopped(pid)
        with self.session() as engine:
            interrupted = engine.call("get_task", workspace_id=workspace, task_id=task["id"])
            self.assertEqual(interrupted["status"], "FAILED")
            self.assertEqual(interrupted["attempts"], 1)
            self.assertIn("not retried", interrupted["error"])

    def test_version_one_metadata_upgrades_without_losing_queries(self):
        with self.session() as engine:
            workspace = engine.call("create_workspace", name="Existing")["id"]
            self.assertEqual(self.query(engine, workspace, "SELECT 7 AS value"), [{"value":7}])
        with closing(sqlite3.connect(self.root / "runtime/metadata.sqlite")) as metadata, metadata:
            metadata.executescript("DROP TABLE local_dataset_receipts; DROP TABLE local_query_environments; DROP TABLE local_datasets; DROP TABLE local_catalogs; DROP TABLE local_dbt_revisions; DROP TABLE local_dbt_projects; PRAGMA user_version=1;")
        with self.session() as engine:
            self.assertEqual(len(engine.call("list_tasks", workspace_id=workspace)), 1)
            self.assertTrue(engine.call("create_dbt_project", workspace_id=workspace, name="New"))
        with closing(sqlite3.connect(self.root / "runtime/metadata.sqlite")) as metadata, metadata:
            self.assertEqual(metadata.execute("PRAGMA user_version").fetchone()[0], 4)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--runtime", type=Path, required=True)
    arguments = parser.parse_args()
    DbtTests.engine = arguments.engine.resolve(strict=True)
    DbtTests.runtime = arguments.runtime.resolve(strict=True)
    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(DbtTests))
    raise SystemExit(not result.wasSuccessful())


if __name__ == "__main__":
    main()
