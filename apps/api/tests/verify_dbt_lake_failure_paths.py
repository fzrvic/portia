#!/usr/bin/env python3
"""Compose failure-path coverage: no failed dbt run may replace a Lake table."""
from __future__ import annotations

import os
import time

from integration_support import ApiIntegrationTestCase


class DbtLakeFailurePathTests(ApiIntegrationTestCase):
    trigger_name: str | None = None
    timeout_runner_recreated = False

    def tearDown(self) -> None:
        if self.trigger_name:
            self.pg_sql(f"DROP TRIGGER IF EXISTS {self.trigger_name} ON lake_table_origins; DROP FUNCTION IF EXISTS {self.trigger_name}_fn();", allow_failure=True)
        if self.timeout_runner_recreated:
            self.compose("up", "-d", "--force-recreate", "dbt-runner")

    def pg_sql(self, sql: str, *, allow_failure: bool = False) -> None:
        command = ("exec", "-T", "postgres", "sh", "-c", 'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "$1"', "psql", sql)
        if allow_failure:
            try:
                self.compose(*command)
            except AssertionError:
                pass
        else:
            self.compose(*command)

    def wait_for_runner(self) -> None:
        for _ in range(self.poll_attempts):
            try:
                # The runner is a Temporal worker, not an HTTP service. Import
                # the worker module and require the container to remain up.
                self.compose("exec", "-T", "dbt-runner", "python", "-c", "import temporal_worker")
                return
            except AssertionError:
                time.sleep(self.poll_seconds)
        self.fail("dbt runner did not become healthy after recreation")

    def wait_for_runner_execution(self, run_id: str) -> None:
        marker = f"dbt activity started run_id={run_id}"
        for _ in range(self.poll_attempts):
            logs = self.compose("logs", "--tail=100", "dbt-runner")
            if marker in logs:
                return
            time.sleep(self.poll_seconds)
        self.fail(f"dbt runner did not start Temporal activity for run {run_id}")

    def wait_active(self, path: str) -> None:
        for _ in range(self.poll_attempts):
            status = self.request(path)["status"]
            if status in {"QUEUED", "RUNNING"}:
                return
            if status in {"COMPLETED", "FAILED", "CANCELLED"}:
                self.fail(f"Run ended before cancellation: {status}")
            time.sleep(self.poll_seconds)
        self.fail(f"Run did not become active: {path}")

    def assert_published_value(self, workspace_id: str, environments: list[dict], schema: str, table: str, expected: int) -> None:
        for environment in environments:
            provider = environment["provider_type"]
            sql = f'SELECT id FROM "{schema}"."{table}"' if provider == "DUCKDB" else f'SELECT id FROM "{schema}__{table}"'
            for _ in range(self.poll_attempts):
                execution = self.request(f"/api/workspaces/{workspace_id}/environments/{environment['id']}/query", "POST", {"sql_text": sql, "purpose": "EDITOR"})
                try:
                    self.wait_for_completion(f"/api/workspaces/{workspace_id}/executions/{execution['id']}")
                    result = self.request(f"/api/workspaces/{workspace_id}/executions/{execution['id']}/result")
                    if result.get("rows") == [{"id": expected}]:
                        break
                except AssertionError:
                    pass
                time.sleep(self.poll_seconds)
            else:
                self.fail(f"{provider} did not preserve published Lake table {schema}.{table} with id={expected}")

    def test_failures_preserve_last_published_lake_table(self) -> None:
        workspace_id, suffix = self.workspace_id(), str(time.time_ns())
        self.wait_for_runner()
        project_name, model_name, lake_name = f"dbt_failure_{suffix}", f"orders_failure_{suffix}", f"lake_failure_{suffix}"
        project = self.request(f"/api/workspaces/{workspace_id}/dbt/projects", "POST", {"name": project_name, "description": "dbt failure-path test"})
        def payload(sql: str, tests: list[dict]) -> dict:
            return {"name": model_name, "path": f"models/{model_name}.sql", "lake_table_name": lake_name, "sql": sql, "tests": tests}
        model = self.request(f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models", "POST", payload("select 1::integer as id", [{"type": "not_null", "column": "id"}]))
        run_endpoint = f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models/{model['id']}/materializations"
        def start() -> tuple[dict, str]:
            run = self.request(run_endpoint, "POST", {})
            return run, f"/api/workspaces/{workspace_id}/dbt/materializations/{run['id']}"
        _, run_url = start(); self.wait_for_completion(run_url)
        lake_table_id = next(table["id"] for table in self.request(f"/api/workspaces/{workspace_id}/lake/tables") if table["name"] == lake_name)
        dataset = self.request(f"/api/workspaces/{workspace_id}/datasets", "POST", {"name": f"Failure dataset {suffix}", "description": "dbt failure-path test", "lake_table_ids": [lake_table_id]})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dataset-jobs/{dataset['id']}")
        environments = [item for item in self.request(f"/api/workspaces/{workspace_id}/environments") if item["provider_type"] in {"DUCKDB", "SQLITE"}]
        self.assertEqual(len(environments), 2)
        schema = f"Failure_dataset_{suffix}"
        self.assert_published_value(workspace_id, environments, schema, lake_name, 1)
        model_endpoint = f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models/{model['id']}"
        self.request(model_endpoint, "PATCH", payload("select 2::integer as id", [{"type": "accepted_values", "column": "id", "values": ["1"]}]))
        _, run_url = start(); self.wait_for_status(run_url, "FAILED")
        self.assert_published_value(workspace_id, environments, schema, lake_name, 1)
        self.compose("up", "-d", "--force-recreate", "dbt-runner", env={"DBT_RUN_TIMEOUT_SECONDS": "1"})
        self.timeout_runner_recreated = True
        self.wait_for_runner()
        self.request(model_endpoint, "PATCH", payload("select * from range(1000000000000) as t(id)", [{"type": "not_null", "column": "id"}]))
        _, run_url = start(); self.wait_for_status(run_url, "FAILED")
        self.assert_published_value(workspace_id, environments, schema, lake_name, 1)
        self.compose("up", "-d", "--force-recreate", "dbt-runner"); self.timeout_runner_recreated = False
        self.wait_for_runner()
        _, run_url = start(); self.wait_active(run_url)
        self.request(f"{run_url}/cancel", "POST", {})
        self.wait_for_status(run_url, "CANCELLED")
        self.assert_published_value(workspace_id, environments, schema, lake_name, 1)
        self.request(model_endpoint, "PATCH", payload("select 2::integer as id", [{"type": "not_null", "column": "id"}]))
        self.trigger_name = f"fail_dbt_registration_{suffix}"
        self.pg_sql(f"CREATE FUNCTION {self.trigger_name}_fn() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'forced dbt registration failure'; END; $$; CREATE TRIGGER {self.trigger_name} BEFORE INSERT OR UPDATE ON lake_table_origins FOR EACH ROW EXECUTE FUNCTION {self.trigger_name}_fn();")
        _, run_url = start(); self.wait_for_status(run_url, "FAILED")
        self.pg_sql(f"DROP TRIGGER {self.trigger_name} ON lake_table_origins; DROP FUNCTION {self.trigger_name}_fn();")
        self.trigger_name = None
        self.assert_published_value(workspace_id, environments, schema, lake_name, 1)
        # A lost Python worker must not be retried generically: the activity
        # might already have uploaded an artifact. Temporal instead reports the
        # heartbeat timeout, Rust marks the run failed, and the prior Lake table
        # stays published.
        self.request(model_endpoint, "PATCH", payload("select * from range(1000000000000) as t(id)", [{"type": "not_null", "column": "id"}]))
        lost_run, lost_run_url = start()
        self.wait_for_runner_execution(lost_run["id"])
        self.compose("kill", "dbt-runner")
        # `docker compose kill` is an operator action and may intentionally
        # suppress the service restart policy; start the replacement worker
        # explicitly so Temporal can finish timeout recovery with capacity
        # restored.
        self.compose("up", "-d", "dbt-runner")
        self.wait_for_runner()
        self.wait_for_status(lost_run_url, "FAILED")
        self.assert_published_value(workspace_id, environments, schema, lake_name, 1)


if __name__ == "__main__":
    import unittest
    unittest.main()
