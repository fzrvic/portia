#!/usr/bin/env python3
"""Static contract check for dbt REST documentation and MCP tool parity.

Run with: python3 apps/api/tests/verify_dbt_api_contract.py
"""
from pathlib import Path
import unittest

import yaml


ROOT = Path(__file__).resolve().parents[3]
OPENAPI = yaml.safe_load((ROOT / "docs/openapi.yaml").read_text())
ROUTES = (ROOT / "apps/api/src/routes/dbt.rs").read_text()
MCP_TOOLS = (ROOT / "apps/api/src/mcp/tools/mod.rs").read_text()
MCP_TYPES = (ROOT / "apps/api/src/mcp/types.rs").read_text()
REST_MODELS = (ROOT / "apps/api/src/models.rs").read_text()


class DbtApiContractTests(unittest.TestCase):
    def test_documented_paths_and_methods_match_the_axum_surface(self):
        expected = {
            "/workspaces/{workspaceId}/dbt/projects": ("/api/workspaces/:workspace_id/dbt/projects", {"get", "post"}),
            "/workspaces/{workspaceId}/dbt/projects/{projectId}": ("/api/workspaces/:workspace_id/dbt/projects/:project_id", {"get", "patch", "delete"}),
            "/workspaces/{workspaceId}/dbt/projects/{projectId}/models": ("/api/workspaces/:workspace_id/dbt/projects/:project_id/models", {"get", "post"}),
            "/workspaces/{workspaceId}/dbt/projects/{projectId}/models/{modelId}": ("/api/workspaces/:workspace_id/dbt/projects/:project_id/models/:model_id", {"get", "patch", "delete"}),
            "/workspaces/{workspaceId}/dbt/projects/{projectId}/models/{modelId}/materializations": ("/api/workspaces/:workspace_id/dbt/projects/:project_id/models/:model_id/materializations", {"post"}),
            "/workspaces/{workspaceId}/dbt/materializations/{runId}": ("/api/workspaces/:workspace_id/dbt/materializations/:run_id", {"get"}),
            "/workspaces/{workspaceId}/dbt/materializations/{runId}/cancel": ("/api/workspaces/:workspace_id/dbt/materializations/:run_id/cancel", {"post"}),
        }
        for documented_path, (route_literal, methods) in expected.items():
            self.assertIn(route_literal, ROUTES)
            self.assertEqual(set(OPENAPI["paths"][documented_path]), methods)

    def test_model_payload_contract_is_shared_by_rest_openapi_and_mcp(self):
        schema = OPENAPI["components"]["schemas"]["DbtModelInput"]
        expected_fields = {"name", "path", "lake_table_name", "sql", "tests"}
        self.assertTrue(expected_fields <= set(schema["properties"]))
        for field in expected_fields:
            self.assertIn(f"pub {field}:", REST_MODELS)
        for field in ("name", "path", "lake_table_name", "sql", "tests"):
            self.assertIn(f"pub(super) {field}:", MCP_TYPES)

        test_schema = OPENAPI["components"]["schemas"]["DbtModelTest"]
        self.assertEqual(test_schema["properties"]["type"]["enum"], ["not_null", "unique", "accepted_values"])
        self.assertEqual(test_schema["properties"]["values"]["maxItems"], 1000)

    def test_mcp_exposes_every_mutating_or_run_rest_operation(self):
        expected_tools = {
            "create_dbt_project",
            "update_dbt_project",
            "delete_dbt_project",
            "create_dbt_model",
            "update_dbt_model",
            "delete_dbt_model",
            "start_dbt_materialization",
            "get_dbt_materialization",
            "cancel_dbt_materialization",
        }
        for tool in expected_tools:
            self.assertIn(f"async fn {tool}", MCP_TOOLS)


if __name__ == "__main__":
    unittest.main()
