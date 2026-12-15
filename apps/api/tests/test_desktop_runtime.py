"""Frozen runtime boundary tests without installing dbt or invoking a shell."""
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import types
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "apps/dbt-runner"))
spec = importlib.util.spec_from_file_location("desktop_runtime", ROOT / "apps/desktop/python/runtime.py")
runtime = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runtime)


class RuntimeTests(unittest.TestCase):
    def invoke(self, database, directory, success=True):
        request = directory / "request.json"
        request.write_text(json.dumps({"database": str(database), "directory": str(directory)}))
        captured = []

        class Runner:
            def invoke(self, arguments):
                captured.extend(arguments)
                artifacts = directory / "artifacts"
                artifacts.mkdir()
                (artifacts / "manifest.json").write_text(json.dumps({"nodes": {"model.portia_desktop_proof.sales_total": {
                    "resource_type": "model", "name": "sales_total", "alias": "sales_total",
                    "unique_id": "model.portia_desktop_proof.sales_total",
                    "original_file_path": str(Path("models") / "sales_total.sql")}}}))
                (artifacts / "run_results.json").write_text(json.dumps({"results": [{"unique_id": "model.portia_desktop_proof.sales_total", "status": "success"}]}))
                return types.SimpleNamespace(success=success, exception="failure")

        module = types.ModuleType("dbt.cli.main")
        module.dbtRunner = Runner
        with patch.dict(sys.modules, {"dbt": types.ModuleType("dbt"), "dbt.cli": types.ModuleType("dbt.cli"), "dbt.cli.main": module}):
            runtime.run(request)
        return captured

    def test_rejects_active_database(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            database = root / "active.duckdb"
            database.touch()
            with self.assertRaisesRegex(ValueError, "private run database"):
                self.invoke(database, root)
            self.assertFalse((root / "project").exists())

    def test_uses_in_process_dbt_and_quotes_native_database_path(self):
        with tempfile.TemporaryDirectory(prefix="portia café ") as tmp:
            root = Path(tmp)
            database = root / "run.duckdb"
            database.touch()
            arguments = self.invoke(database, root)
            self.assertEqual(arguments[0], "build")
            self.assertIn("--no-send-anonymous-usage-stats", arguments)
            profile = (root / "project/profiles.yml").read_text(encoding="utf-8")
            self.assertIn(json.dumps(str(database.resolve())), profile)
            self.assertEqual(database.read_bytes(), b"")

    def test_propagates_failed_build(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            database = root / "run.duckdb"
            database.touch()
            with self.assertRaisesRegex(RuntimeError, "dbt build failed"):
                self.invoke(database, root, success=False)


if __name__ == "__main__":
    unittest.main()
