#!/usr/bin/env python3
"""DuckDB-only environment contract; opt into live checks with RUN_ENVIRONMENT_INTEGRATION=1."""
import os
from pathlib import Path
import unittest

import yaml
from integration_support import ApiIntegrationTestCase

ROOT = Path(__file__).resolve().parents[3]


class EnvironmentContractTests(unittest.TestCase):
    def test_environment_provider_schema_is_duckdb_only(self):
        api = yaml.safe_load((ROOT / "docs/openapi.yaml").read_text())
        create = api["paths"]["/workspaces/{workspaceId}/environments"]["post"]
        properties = create["requestBody"]["content"]["application/json"]["schema"]["properties"]
        self.assertEqual(properties["provider_type"]["enum"], ["DUCKDB"])
        self.assertEqual(api["components"]["schemas"]["DataEnvironment"]["properties"]["provider_type"]["enum"], ["DUCKDB"])

    def test_sqlite_remains_a_raw_import_format(self):
        api = yaml.safe_load((ROOT / "docs/openapi.yaml").read_text())
        self.assertIn("SQLITE", api["components"]["schemas"]["RawFile"]["properties"]["format"]["enum"])


@unittest.skipUnless(os.environ.get("RUN_ENVIRONMENT_INTEGRATION") == "1", "requires running API, PostgreSQL, and Temporal worker")
class EnvironmentApiTests(ApiIntegrationTestCase):
    def test_active_environments_are_duckdb_only(self):
        environments = self.request(f"/api/workspaces/{self.workspace_id()}/environments")
        self.assertTrue(environments)
        self.assertTrue(all(item["provider_type"] == "DUCKDB" for item in environments))

    def test_sqlite_creation_is_rejected_without_adding_an_environment(self):
        path = f"/api/workspaces/{self.workspace_id()}/environments"
        before = self.request(path)
        status, _ = self.request_with_status(path, "POST", {"name": "Unsupported SQLite", "provider_type": "SQLITE"})
        self.assertEqual(status, 400)
        self.assertEqual({item["id"] for item in self.request(path)}, {item["id"] for item in before})

    def test_duckdb_queries_keep_the_result_limit(self):
        workspace = self.workspace_id()
        environment = self.request(f"/api/workspaces/{workspace}/environments")[0]
        job = self.request(f"/api/workspaces/{workspace}/environments/{environment['id']}/query", "POST", {"sql_text": "SELECT * FROM range(1002)", "purpose": "EDITOR"})
        self.wait_for_completion(f"/api/workspaces/{workspace}/executions/{job['id']}")
        result = self.request(f"/api/workspaces/{workspace}/executions/{job['id']}/result")
        self.assertEqual(result["rowCount"], 1000)
        self.assertEqual(len(result["rows"]), 1000)
        self.assertTrue(result["truncated"])


if __name__ == "__main__":
    unittest.main()
