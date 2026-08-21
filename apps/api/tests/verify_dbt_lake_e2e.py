#!/usr/bin/env python3
"""Compose integration: dbt model -> Lake table -> refreshed DuckDB and SQLite."""
from __future__ import annotations

import time

from integration_support import ApiIntegrationTestCase


class DbtLakeE2ETests(ApiIntegrationTestCase):
    def wait_for_refresh(self, workspace_id: str, environment_id: str, baseline: int) -> None:
        for _ in range(self.poll_attempts):
            states = self.request(f"/api/workspaces/{workspace_id}/lake/refresh-state")
            if any(state["environment_id"] == environment_id and state.get("applied_lake_revision", 0) > baseline for state in states):
                return
            time.sleep(self.poll_seconds)
        self.fail(f"Environment {environment_id} did not refresh after Lake revision {baseline}")

    def assert_environment_value(self, workspace_id: str, environment: dict, dataset_schema: str, lake_name: str, expected: int) -> None:
        if environment["provider_type"] == "DUCKDB":
            sql = f'SELECT id FROM "{dataset_schema}"."{lake_name}"'
        elif environment["provider_type"] == "SQLITE":
            sql = f'SELECT id FROM "{dataset_schema}__{lake_name}"'
        else:
            self.fail(f"Unsupported environment provider: {environment['provider_type']}")
        for _ in range(self.poll_attempts):
            execution = self.request(f"/api/workspaces/{workspace_id}/environments/{environment['id']}/query", "POST", {"sql_text": sql, "purpose": "EDITOR"})
            try:
                self.wait_for_completion(f"/api/workspaces/{workspace_id}/executions/{execution['id']}")
                result = self.request(f"/api/workspaces/{workspace_id}/executions/{execution['id']}/result")
                if result.get("rows") == [{"id": expected}]:
                    return
            except AssertionError:
                pass
            time.sleep(self.poll_seconds)
        self.fail(f"{environment['provider_type']} did not expose {dataset_schema}.{lake_name} with id={expected}")

    def test_dbt_revisions_refresh_both_environments(self) -> None:
        workspace_id = self.workspace_id()
        suffix = str(time.time_ns())
        project_name, model_name, lake_name = (f"dbt_e2e_{suffix}", f"orders_e2e_{suffix}", f"lake_e2e_{suffix}")
        project = self.request(f"/api/workspaces/{workspace_id}/dbt/projects", "POST", {"name": project_name, "description": "dbt Lake e2e"})
        def payload(name: str, lake: str, sql: str) -> dict:
            return {"name": name, "path": f"models/{name}.sql", "lake_table_name": lake, "sql": sql, "tests": [{"type": "not_null", "column": "id"}]}
        model = self.request(f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models", "POST", payload(model_name, lake_name, "select 1::integer as id"))
        start_path = f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models/{model['id']}/materializations"
        first = self.request(start_path, "POST", {})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dbt/materializations/{first['id']}")
        lake_table_id = next(table["id"] for table in self.request(f"/api/workspaces/{workspace_id}/lake/tables") if table["name"] == lake_name)
        states = self.request(f"/api/workspaces/{workspace_id}/lake/refresh-state")
        baseline = max(state.get("applied_lake_revision", 0) for state in states)
        dataset_name = f"Dataset e2e {suffix}"
        dataset = self.request(f"/api/workspaces/{workspace_id}/datasets", "POST", {"name": dataset_name, "description": "dbt e2e", "lake_table_ids": [lake_table_id]})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dataset-jobs/{dataset['id']}")
        environments = [environment for environment in self.request(f"/api/workspaces/{workspace_id}/environments") if environment["provider_type"] in {"DUCKDB", "SQLITE"}]
        self.assertEqual({environment["provider_type"] for environment in environments}, {"DUCKDB", "SQLITE"})
        for environment in environments:
            self.wait_for_refresh(workspace_id, environment["id"], baseline)
        baseline = max(state.get("applied_lake_revision", 0) for state in self.request(f"/api/workspaces/{workspace_id}/lake/refresh-state"))
        secondary_model_name, secondary_lake_name = f"payments_e2e_{suffix}", f"lake_e2e_secondary_{suffix}"
        secondary_model = self.request(
            f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models", "POST",
            payload(secondary_model_name, secondary_lake_name, "select 7::integer as id"),
        )
        secondary_start = f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models/{secondary_model['id']}/materializations"
        secondary = self.request(secondary_start, "POST", {})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dbt/materializations/{secondary['id']}")
        secondary_lake_table_id = next(table["id"] for table in self.request(f"/api/workspaces/{workspace_id}/lake/tables") if table["name"] == secondary_lake_name)
        secondary_dataset = self.request(
            f"/api/workspaces/{workspace_id}/datasets", "POST",
            {"name": f"Dataset e2e secondary {suffix}", "description": "dbt e2e unaffected dataset", "lake_table_ids": [secondary_lake_table_id]},
        )
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dataset-jobs/{secondary_dataset['id']}")
        for environment in environments:
            self.assert_environment_value(workspace_id, environment, f"Dataset_e2e_secondary_{suffix}", secondary_lake_name, 7)
        baseline = max(state.get("applied_lake_revision", 0) for state in self.request(f"/api/workspaces/{workspace_id}/lake/refresh-state"))
        self.request(f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models/{model['id']}", "PATCH", payload(model_name, lake_name, "select 2::integer as id"))
        second = self.request(start_path, "POST", {})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dbt/materializations/{second['id']}")
        for environment in environments:
            self.wait_for_refresh(workspace_id, environment["id"], baseline)
            self.assert_environment_value(workspace_id, environment, f"Dataset_e2e_{suffix}", lake_name, 2)
            self.assert_environment_value(workspace_id, environment, f"Dataset_e2e_secondary_{suffix}", secondary_lake_name, 7)


if __name__ == "__main__":
    import unittest
    unittest.main()
