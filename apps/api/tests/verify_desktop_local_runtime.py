"""Native local workflow and crash recovery acceptance tests; no server or Docker."""
import argparse
from pathlib import Path
import sqlite3
from contextlib import closing
import subprocess
import tempfile
import time
import unittest

from desktop_support import EngineSession

LONG_QUERY = "SELECT sum(sin(a.range) + cos(b.range)) FROM range(1000000000) a, range(1000000000) b"


class LocalRuntimeTests(unittest.TestCase):
    executable = None

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(prefix="portia local café ")
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.fixture = self.root / "source.sqlite"
        with closing(sqlite3.connect(self.fixture)) as db, db:
            db.executescript("CREATE TABLE sales(id INTEGER, amount REAL); INSERT INTO sales VALUES (1,12.5),(2,7.5),(3,NULL);")

    def engine(self):
        return EngineSession(self.executable, self.root / "runtime")

    def workspace(self, engine, name="Analytics"):
        return engine.call("create_workspace", name=name)["id"]

    def submit(self, engine, workspace, sql):
        return engine.call("submit_query", workspace_id=workspace, sql=sql)

    def test_import_query_persisted_results_and_workspace_isolation(self):
        with self.engine() as engine:
            first = self.workspace(engine)
            second = self.workspace(engine, "Other")
            imported = engine.call("import_sqlite", workspace_id=first, source=str(self.fixture), table="sales")
            self.assertEqual(engine.wait_task(first, imported["id"])["status"], "COMPLETED")
            task = self.submit(engine, first, "SELECT cast(sum(amount) AS DOUBLE) total FROM sales")
            completed = engine.wait_task(first, task["id"])
            self.assertEqual(completed["result"]["rows"], [{"total": 20.0}])
            with self.assertRaisesRegex(RuntimeError, "not found"):
                engine.call("get_task", workspace_id=second, task_id=task["id"])
            with self.assertRaisesRegex(RuntimeError, "not found"):
                engine.call("cancel_task", workspace_id=second, task_id=task["id"])
            self.assertEqual(engine.call("list_tasks", workspace_id=second), [])
        with self.engine() as engine:
            self.assertEqual(len(engine.call("list_workspaces")), 2)
            self.assertEqual(engine.call("get_task", workspace_id=first, task_id=task["id"])["result"], completed["result"])

    def test_cancel_running_query_and_shutdown_are_responsive(self):
        with self.engine() as engine:
            workspace = self.workspace(engine)
            task = self.submit(engine, workspace, LONG_QUERY)
            engine.wait_task(workspace, task["id"], lambda task: task["status"] == "PROCESSING")
            start = time.monotonic()
            engine.call("cancel_task", workspace_id=workspace, task_id=task["id"])
            self.assertEqual(engine.wait_task(workspace, task["id"])["status"], "CANCELLED")
            self.assertLess(time.monotonic() - start, 3)
            # Register another interrupt and then exit through EOF while it is running.
            task = self.submit(engine, workspace, LONG_QUERY)
            engine.wait_task(workspace, task["id"], lambda task: task["status"] == "PROCESSING")
        with self.engine() as engine:
            self.assertEqual(engine.call("get_task", workspace_id=workspace, task_id=task["id"])["status"], "CANCELLED")

    def test_crashed_queries_resume_and_queued_work_survives(self):
        with self.engine() as engine:
            workspace = self.workspace(engine)
            running = self.submit(engine, workspace, LONG_QUERY)
            engine.wait_task(workspace, running["id"], lambda task: task["status"] == "PROCESSING")
            queued = self.submit(engine, workspace, "SELECT 7 AS value")
            engine.crash()
        with self.engine() as engine:
            resumed = engine.wait_task(workspace, running["id"], lambda task: task["attempts"] >= 2)
            self.assertEqual(resumed["status"], "PROCESSING")
            engine.call("cancel_task", workspace_id=workspace, task_id=running["id"])
            self.assertEqual(engine.wait_task(workspace, queued["id"])["result"]["rows"], [{"value": 7}])

    def test_interrupted_import_is_not_retried_and_its_transaction_rolls_back(self):
        with closing(sqlite3.connect(self.fixture)) as db, db:
            db.execute("CREATE TABLE large(id INTEGER)")
            db.executemany("INSERT INTO large VALUES(?)", ((value,) for value in range(200_000)))
        with self.engine() as engine:
            workspace = self.workspace(engine)
            task = engine.call("import_sqlite", workspace_id=workspace, source=str(self.fixture), table="large")
            engine.wait_task(workspace, task["id"], lambda task: task["checkpoint"].get("phase") == "importing")
            engine.crash()
        with self.engine() as engine:
            interrupted = engine.call("get_task", workspace_id=workspace, task_id=task["id"])
            self.assertEqual(interrupted["status"], "FAILED")
            self.assertEqual(interrupted["attempts"], 1)
            self.assertIn("not retried", interrupted["error"])
            query = self.submit(engine, workspace, "SELECT count(*) AS count FROM information_schema.tables WHERE table_name='large'")
            self.assertEqual(engine.wait_task(workspace, query["id"])["result"]["rows"], [{"count": 0}])

    def test_failed_import_rolls_back_and_queries_cannot_write_external_files(self):
        with closing(sqlite3.connect(self.fixture)) as db, db:
            db.executescript("CREATE TABLE invalid(id INTEGER); INSERT INTO invalid VALUES(1),('text');")
        with self.engine() as engine:
            workspace = self.workspace(engine)
            task = engine.call("import_sqlite", workspace_id=workspace, source=str(self.fixture), table="invalid")
            self.assertEqual(engine.wait_task(workspace, task["id"])["status"], "FAILED")
            destination = self.root / "must-not-exist.csv"
            for sql in ("CREATE TABLE denied(id INT)", f"COPY (SELECT 1) TO '{destination.as_posix()}'", "SET enable_external_access=true"):
                task = self.submit(engine, workspace, sql)
                self.assertEqual(engine.wait_task(workspace, task["id"])["status"], "FAILED")
            self.assertFalse(destination.exists())
            task = self.submit(engine, workspace, "SELECT count(*) AS count FROM information_schema.tables WHERE table_name='invalid'")
            self.assertEqual(engine.wait_task(workspace, task["id"])["result"]["rows"], [{"count": 0}])

    def test_second_process_cannot_open_the_same_runtime(self):
        with self.engine() as engine:
            self.workspace(engine)
            second = subprocess.run([str(self.executable), str(self.root / "runtime"), "unused"], capture_output=True, text=True, timeout=5)
            self.assertNotEqual(second.returncode, 0)
            self.assertIn("already open", second.stderr)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", type=Path, required=True)
    args = parser.parse_args()
    LocalRuntimeTests.executable = args.engine.resolve(strict=True)
    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(LocalRuntimeTests))
    raise SystemExit(not result.wasSuccessful())


if __name__ == "__main__":
    main()
