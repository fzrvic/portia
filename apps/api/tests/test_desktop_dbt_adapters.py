"""Local adapters retain the hosted executor's validation and artifact contracts."""
import asyncio
import json
from pathlib import Path
import sys
import tempfile
import unittest
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "apps/dbt-runner"))
sys.path.insert(0, str(ROOT / "apps/desktop/python"))
from local_execution import InProcessDbt, ProjectRenderer, RevisionHydrator, execute
from runner_validation import render_lake_sources, render_model_tests


class LocalDbtAdapterTests(unittest.TestCase):
    def test_empty_sources_and_tests_render_explicit_yaml_arrays(self):
        self.assertIn("tables: []", render_lake_sources([]))
        self.assertIn("columns: []", render_model_tests("answer", []))

    def test_profile_uses_connect_configuration_and_quotes_native_paths(self):
        with tempfile.TemporaryDirectory(prefix="portia café ") as tmp:
            directory = Path(tmp)
            revision = {"models": [{"name":"answer", "sql":"select 42", "tests":[]}]}
            RevisionHydrator(revision).hydrate(None, directory)
            database = directory / "materialized.duckdb"
            profiles, artifacts = ProjectRenderer(revision)(None, directory, database, [])
            text = (profiles / "profiles.yml").read_text(encoding="utf-8")
            self.assertIn("path: " + json.dumps(str(database)), text)
            options = json.loads(text.split("config_options: ")[1])
            self.assertFalse(options["enable_external_access"])
            self.assertTrue(options["lock_configuration"])
            self.assertFalse(options["autoload_known_extensions"])
            self.assertEqual(artifacts, directory / "artifacts")
            self.assertIn("columns: []", (directory / "models/answer_tests.yml").read_text())

    def test_rejects_source_database_outside_the_private_run(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            active = directory / "active.duckdb"
            active.touch()
            with self.assertRaisesRegex(ValueError, "private workspace snapshot"):
                execute({"directory":str(directory), "snapshot":str(active)})

    def test_in_process_adapter_rejects_arbitrary_process_commands(self):
        with self.assertRaisesRegex(ValueError, "controlled dbt build"):
            asyncio.run(InProcessDbt().run(["python", "untrusted.py"]))


if __name__ == "__main__":
    unittest.main()
