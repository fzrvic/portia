import sys
import asyncio
import subprocess
import shutil
from unittest.mock import patch
import unittest
from tempfile import TemporaryDirectory
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from runner_validation import (
    dbt_build_command,
    dbt_failure_detail,
    parse_uuid,
    redact_error,
    render_lake_sources,
    render_model_tests,
    validate_materialization_artifacts,
    validate_model_name,
)
from project_layout import enforce_project_layout
from lake_catalog import copy_catalog_snapshot, workspace_catalog_path
from platform_packages import hydrate_platform_packages
from runner_limits import configured_memory_limit_bytes, configured_timeout_seconds, memory_limit_preexec, run_limited_process
from app import RunRequest, RunnerExecutionError
from temporal_worker import configured_metrics_port

try:
    import duckdb
except ImportError:
    duckdb = None


class RedactionTests(unittest.TestCase):
    def test_redacts_key_value_and_url_credentials(self):
        message = "api_key=top-secret postgres://alice:db-password@db.example/app"

        redacted = redact_error(message)

        self.assertNotIn("top-secret", redacted)
        self.assertNotIn("db-password", redacted)
        self.assertIn("[REDACTED]", redacted)

    def test_reports_dbt_stdout_when_stderr_is_empty(self):
        detail = dbt_failure_detail("Compilation Error: token=top-secret", "")

        self.assertIn("Compilation Error", detail)
        self.assertNotIn("top-secret", detail)
        self.assertIn("token=[REDACTED]", detail)


class PrometheusConfigurationTests(unittest.TestCase):
    def test_accepts_valid_metrics_port(self):
        self.assertEqual(configured_metrics_port("9100"), 9100)

    def test_rejects_out_of_range_metrics_port(self):
        with self.assertRaises(ValueError):
            configured_metrics_port("0")
        with self.assertRaises(ValueError):
            configured_metrics_port("65536")


class RequestValidationTests(unittest.TestCase):
    def test_rejects_non_uuid_identifiers(self):
        with self.assertRaises(ValueError):
            parse_uuid("not-a-uuid")

    def test_rejects_path_like_model_name(self):
        with self.assertRaises(ValueError):
            validate_model_name("../orders")

    def test_temporal_payload_is_converted_to_the_immutable_execution_contract(self):
        run_id = "34e3ff74-04e5-4ab4-b920-60ccebc28c70"

        request = RunRequest.from_payload({
            "run_id": run_id, "workspace_id": run_id, "project_id": run_id,
            "revision_id": run_id, "model_id": run_id, "model_name": "orders",
            "test_definitions": [],
        })

        self.assertEqual(str(request.run_id), run_id)
        self.assertEqual(request.model_name, "orders")

    def test_temporal_payload_rejects_missing_or_untrusted_fields(self):
        with self.assertRaises(RunnerExecutionError):
            RunRequest.from_payload({"model_name": "../orders"})



class LakeSourceTests(unittest.TestCase):
    def test_generated_sources_are_deterministic_and_escape_table_names(self):
        sources = render_lake_sources(["orders", "orders", "a: table"])
        self.assertEqual(sources.count('name: "orders"'), 1)
        self.assertIn('name: "a: table"', sources)
        self.assertIn("name: learnsql_lake", sources)
        self.assertIn("schema: main", sources)

    def test_workspace_catalog_path_converts_uuid_to_a_path_component(self):
        workspace_id = parse_uuid("34e3ff74-04e5-4ab4-b920-60ccebc28c70")

        path = workspace_catalog_path(Path("/repository/lake"), workspace_id)

        self.assertEqual(
            path,
            Path("/repository/lake/34e3ff74-04e5-4ab4-b920-60ccebc28c70/catalog.duckdb"),
        )

    def test_catalog_snapshot_is_private_to_the_run_worktree(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            catalog = root / "catalog.duckdb"
            catalog.write_text("metadata")
            worktree = root / "run"
            worktree.mkdir()

            snapshot = copy_catalog_snapshot(catalog, worktree)

            self.assertEqual(snapshot, worktree / "lake-catalog.duckdb")
            self.assertEqual(snapshot.read_text(), "metadata")


class BuildCommandTests(unittest.TestCase):
    def test_uses_dbt_build_to_gate_promotion_on_tests(self):
        self.assertEqual(
            dbt_build_command("orders"), ["dbt", "build", "--select", "+orders"]
        )


@unittest.skipUnless(
    duckdb is not None and shutil.which("dbt"),
    "requires the dbt-duckdb runner dependencies",
)
class SourceAndUpstreamIntegrationTests(unittest.TestCase):
    def test_generated_lake_source_and_upstream_graph_are_built(self):
        with TemporaryDirectory() as directory:
            project = Path(directory)
            models = project / "models"
            profiles = project / "profiles"
            models.mkdir()
            profiles.mkdir()
            target = project / "target.duckdb"
            project.joinpath("dbt_project.yml").write_text(
                "name: source_graph_contract\nversion: '1.0'\nprofile: source_graph_contract\nmodel-paths: ['models']\n"
            )
            profiles.joinpath("profiles.yml").write_text(
                "source_graph_contract:\n  target: dev\n  outputs:\n    dev:\n      type: duckdb\n      path: " + str(target) + "\n"
            )
            connection = duckdb.connect(str(target))
            connection.execute("create table orders (id integer, status varchar)")
            connection.execute("insert into orders values (1, 'open')")
            connection.close()
            models.joinpath("learnsql_lake_sources.yml").write_text(render_lake_sources(["orders"]))
            models.joinpath("upstream.sql").write_text(
                "select id, status from {{ source('learnsql_lake', 'orders') }}"
            )
            models.joinpath("final.sql").write_text("select id from {{ ref('upstream') }}")

            result = subprocess.run(
                dbt_build_command("final") + ["--project-dir", str(project), "--profiles-dir", str(profiles)],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            connection = duckdb.connect(str(target), read_only=True)
            self.assertEqual(connection.execute("select * from upstream").fetchall(), [(1, "open")])
            self.assertEqual(connection.execute("select * from final").fetchall(), [(1,)])
            connection.close()


class ControlledTestContractTests(unittest.TestCase):
    def test_renders_only_validated_generic_tests(self):
        rendered = render_model_tests("orders", [
            {"type": "not_null", "column": "id"},
            {"type": "accepted_values", "column": "status", "values": ["open", "closed"]},
        ])
        self.assertIn("- not_null", rendered)
        self.assertIn("accepted_values", rendered)
        self.assertIn('"open"', rendered)

    def test_rejects_uncontrolled_test_types(self):
        with self.assertRaises(ValueError):
            render_model_tests("orders", [{"type": "relationships", "column": "id"}])


class MaterializationArtifactTests(unittest.TestCase):
    def test_accepts_successful_requested_model(self):
        node = {"resource_type": "model", "name": "orders", "alias": "orders", "original_file_path": "models/orders.sql", "unique_id": "model.learnsql.orders"}
        self.assertEqual(
            validate_materialization_artifacts("orders", {"nodes": {node["unique_id"]: node}}, {"results": [{"unique_id": node["unique_id"], "status": "success"}]}),
            "orders",
        )

    def test_rejects_missing_or_failed_requested_model(self):
        with self.assertRaises(ValueError):
            validate_materialization_artifacts("orders", {"nodes": {}}, {"results": []})
        node = {"resource_type": "model", "name": "orders", "alias": "orders", "original_file_path": "models/orders.sql", "unique_id": "model.learnsql.orders"}
        with self.assertRaises(ValueError):
            validate_materialization_artifacts("orders", {"nodes": {node["unique_id"]: node}}, {"results": [{"unique_id": node["unique_id"], "status": "error"}]})


class RunnerLimitTests(unittest.TestCase):
    def test_validates_memory_limit_configuration(self):
        self.assertEqual(configured_memory_limit_bytes("256"), 256 * 1024 * 1024)
        with patch.dict("os.environ", {}, clear=True):
            self.assertEqual(configured_memory_limit_bytes(), 4096 * 1024 * 1024)
        with self.assertRaises(ValueError):
            configured_memory_limit_bytes("255")

    def test_validates_timeout_configuration(self):
        self.assertEqual(configured_timeout_seconds("1"), 1)
        self.assertEqual(configured_timeout_seconds("1500"), 1500)
        with self.assertRaises(ValueError):
            configured_timeout_seconds("1501")

    def test_timeout_kills_a_long_running_child(self):
        async def run():
            return await run_limited_process(
                [sys.executable, "-c", "import time; time.sleep(2)"], 1, 256 * 1024 * 1024
            )
        _stdout, _stderr, _code, timed_out = asyncio.run(run())
        self.assertTrue(timed_out)

    @unittest.skipUnless(sys.platform.startswith("linux"), "RLIMIT_AS is validated in the Linux runner")
    def test_memory_limit_stops_an_exhausting_child_process(self):
        result = subprocess.run(
            [sys.executable, "-c", "bytearray(128 * 1024 * 1024)"],
            preexec_fn=memory_limit_preexec(64 * 1024 * 1024),
            capture_output=True,
            check=False,
        )
        self.assertNotEqual(result.returncode, 0)



class ProjectLayoutTests(unittest.TestCase):
    def test_removes_user_controlled_configuration_and_keeps_model_sql(self):
        with TemporaryDirectory() as directory:
            project = Path(directory)
            (project / "models").mkdir()
            (project / "models" / "orders.sql").write_text("select 1")
            (project / "models" / "schema.yml").write_text("version: 2")
            (project / "dbt_project.yml").write_text("on-run-start: ['select 1']")
            (project / "macros").mkdir()
            (project / "macros" / "unsafe.sql").write_text("{% macro unsafe() %}{% endmacro %}")
            enforce_project_layout(project)
            self.assertTrue((project / "models" / "orders.sql").exists())
            self.assertFalse((project / "models" / "schema.yml").exists())
            self.assertFalse((project / "dbt_project.yml").exists())
            self.assertFalse((project / "macros").exists())


class PlatformPackageTests(unittest.TestCase):
    def test_copies_vendor_tree_and_matching_manifest(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            platform = root / "platform"
            (platform / "dbt_packages" / "dbt_utils").mkdir(parents=True)
            (platform / "dbt_packages" / "dbt_utils" / "package.yml").write_text("name: dbt_utils")
            (platform / "packages.yml").write_text("packages: []")
            (platform / "package-lock.yml").write_text("packages: []")
            project = root / "project"
            project.mkdir()

            hydrate_platform_packages(platform, project)

            self.assertTrue((project / "dbt_packages" / "dbt_utils" / "package.yml").is_file())
            self.assertEqual((project / "packages.yml").read_text(), "packages: []")
            self.assertEqual((project / "package-lock.yml").read_text(), "packages: []")

    def test_fails_closed_when_manifest_is_missing(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "platform" / "dbt_packages").mkdir(parents=True)
            (root / "platform" / "packages.yml").write_text("packages: []")
            (root / "project").mkdir()

            with self.assertRaisesRegex(FileNotFoundError, "platform dbt packages"):
                hydrate_platform_packages(root / "platform", root / "project")


if __name__ == "__main__":
    unittest.main()
