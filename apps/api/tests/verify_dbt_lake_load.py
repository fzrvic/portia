#!/usr/bin/env python3
"""Compose load check for refresh coalescing and workspace dbt admission."""
from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import time

from integration_support import ApiIntegrationTestCase


class DbtLakeLoadTests(ApiIntegrationTestCase):
    event_burst = 24
    contention_requests = 12

    def pg_scalar(self, sql: str) -> int:
        output = self.compose(
            "exec", "-T", "postgres", "sh", "-c",
            'psql -At -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "$1"',
            "psql", sql,
        ).strip()
        self.assertTrue(output, f"PostgreSQL returned no scalar for: {sql}")
        return int(output)

    def wait_for_refresh_revision(self, workspace_id: str, revision: int) -> None:
        for _ in range(self.poll_attempts):
            states = self.request(f"/api/workspaces/{workspace_id}/lake/refresh-state")
            if states and all(state.get("applied_lake_revision", 0) >= revision for state in states):
                return
            time.sleep(self.poll_seconds)
        self.fail(f"workspace {workspace_id} did not apply Lake revision {revision}")

    def wait_for_dispatcher_idle(self, workspace_id: str) -> None:
        sql = (
            "SELECT "
            "(SELECT count(*) FROM workspace_lake_refresh_jobs "
            f"WHERE workspace_id='{workspace_id}' AND status IN ('QUEUED', 'RUNNING')) + "
            "(SELECT count(*) FROM lake_change_outbox "
            f"WHERE workspace_id='{workspace_id}' AND dispatched_at IS NULL)"
        )
        for _ in range(self.poll_attempts):
            if self.pg_scalar(sql) == 0:
                return
            time.sleep(self.poll_seconds)
        self.fail(f"workspace {workspace_id} dispatcher did not become idle")

    def test_workspace_refresh_coalesces_and_materialization_is_admitted_once(self) -> None:
        workspace_id, suffix = self.workspace_id(), str(time.time_ns())
        project = self.request(
            f"/api/workspaces/{workspace_id}/dbt/projects", "POST",
            {"name": f"dbt_load_{suffix}", "description": "dbt Lake load check"},
        )
        model_name, lake_name = f"orders_load_{suffix}", f"lake_load_{suffix}"
        model_payload = {
            "name": model_name,
            "path": f"models/{model_name}.sql",
            "lake_table_name": lake_name,
            "sql": "select 1::integer as id",
            "tests": [{"type": "not_null", "column": "id"}],
        }
        model = self.request(
            f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models", "POST", model_payload,
        )
        run_path = f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models/{model['id']}/materializations"
        initial_run = self.request(run_path, "POST", {})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dbt/materializations/{initial_run['id']}")
        lake_table_id = next(table["id"] for table in self.request(f"/api/workspaces/{workspace_id}/lake/tables") if table["name"] == lake_name)
        dataset = self.request(
            f"/api/workspaces/{workspace_id}/datasets", "POST",
            {"name": f"Load dataset {suffix}", "description": "dbt Lake load check", "lake_table_ids": [lake_table_id]},
        )
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dataset-jobs/{dataset['id']}")
        self.wait_for_dispatcher_idle(workspace_id)

        jobs_before = self.pg_scalar(f"SELECT count(*) FROM workspace_lake_refresh_jobs WHERE workspace_id='{workspace_id}'")
        self.compose(
            "exec", "-T", "postgres", "sh", "-c",
            'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "$1"',
            "psql",
            "INSERT INTO lake_change_outbox (workspace_id,lake_table_id,change_type,producer_type,producer_id) "
            f"SELECT '{workspace_id}', '{lake_table_id}', 'MATERIALIZED', 'LOAD_TEST', gen_random_uuid() FROM generate_series(1, {self.event_burst});",
        )
        revision = self.pg_scalar(f"SELECT revision FROM workspace_lake_revisions WHERE workspace_id='{workspace_id}'")
        self.wait_for_refresh_revision(workspace_id, revision)
        self.wait_for_dispatcher_idle(workspace_id)
        jobs_after = self.pg_scalar(f"SELECT count(*) FROM workspace_lake_refresh_jobs WHERE workspace_id='{workspace_id}'")
        self.assertEqual(jobs_after - jobs_before, 1, "a single transactional event burst must produce one workspace refresh")

        slow_payload = {**model_payload, "sql": "select * from range(1000000000000) as t(id)"}
        self.request(f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models/{model['id']}", "PATCH", slow_payload)
        active = self.request(run_path, "POST", {})
        active_path = f"/api/workspaces/{workspace_id}/dbt/materializations/{active['id']}"
        self.wait_for_status(active_path, "RUNNING")
        with ThreadPoolExecutor(max_workers=self.contention_requests) as executor:
            responses = list(executor.map(lambda _: self.request_with_status(run_path, "POST", {}), range(self.contention_requests)))
        self.assertTrue(all(status == 409 for status, _ in responses), responses)
        self.request(f"{active_path}/cancel", "POST", {})
        self.wait_for_status(active_path, "CANCELLED")
        print(f"load-check: {self.event_burst} events -> {jobs_after - jobs_before} refresh job; {self.contention_requests}/{self.contention_requests} concurrent starts rejected")


if __name__ == "__main__":
    import unittest
    unittest.main()
