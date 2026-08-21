#!/usr/bin/env python3
"""Compose production-like drill for the fixed seven-day dbt retention policy."""
from __future__ import annotations

import time

from integration_support import ApiIntegrationTestCase


class DbtRetentionDrill(ApiIntegrationTestCase):
    def pg_scalar(self, sql: str) -> str:
        return self.compose("exec", "-T", "postgres", "sh", "-c", 'psql -At -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "$1"', "psql", sql).strip()

    def s3_count(self, prefix: str) -> int:
        code = "import boto3,os; c=boto3.client('s3',endpoint_url=os.environ['S3_ENDPOINT'],aws_access_key_id=os.environ['S3_ACCESS_KEY_ID'],aws_secret_access_key=os.environ['S3_SECRET_ACCESS_KEY']); print(c.list_objects_v2(Bucket=os.environ['S3_BUCKET'],Prefix=os.environ['PREFIX']).get('KeyCount',0))"
        return int(self.compose("exec", "-T", "dbt-runner", "sh", "-c", "PREFIX=\"$1\" python -c \"$2\"", "sh", prefix, code).strip())

    def wait_for_purge(self, purge_run: str, purge_revision: str, retain_run: str) -> None:
        for _ in range(self.poll_attempts):
            purged_run = self.pg_scalar(f"SELECT artifacts_purged_at IS NOT NULL FROM dbt_materialization_runs WHERE id='{purge_run}'")
            purged_revision = self.pg_scalar(f"SELECT storage_purged_at IS NOT NULL FROM dbt_project_revisions WHERE id='{purge_revision}'")
            retained = self.pg_scalar(f"SELECT artifacts_purged_at IS NULL FROM dbt_materialization_runs WHERE id='{retain_run}'")
            if purged_run == purged_revision == retained == "t":
                return
            time.sleep(self.poll_seconds)
        self.fail("retention scheduler did not produce the expected purge/retain result")

    def create_run(self, workspace_id: str, suffix: str, value: int) -> tuple[dict, dict, dict]:
        project = self.request(f"/api/workspaces/{workspace_id}/dbt/projects", "POST", {"name": f"retention_drill_{suffix}", "description": "disposable retention drill"})
        model_name, lake_name = f"orders_retention_{suffix}", f"lake_retention_{suffix}"
        payload = {"name": model_name, "path": f"models/{model_name}.sql", "lake_table_name": lake_name, "sql": f"select {value}::integer as id", "tests": [{"type": "not_null", "column": "id"}]}
        model = self.request(f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models", "POST", payload)
        path = f"/api/workspaces/{workspace_id}/dbt/projects/{project['id']}/models/{model['id']}/materializations"
        run = self.request(path, "POST", {})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dbt/materializations/{run['id']}")
        return project, model, run

    def test_seven_day_retention_lifecycle(self) -> None:
        workspace_id, suffix = self.workspace_id(), str(time.time_ns())
        purge_project, purge_model, old_run = self.create_run(workspace_id, f"purge_{suffix}", 1)
        lake_name = f"lake_retention_purge_{suffix}"
        lake_id = next(item["id"] for item in self.request(f"/api/workspaces/{workspace_id}/lake/tables") if item["name"] == lake_name)
        dataset = self.request(f"/api/workspaces/{workspace_id}/datasets", "POST", {"name": f"Retention drill {suffix}", "description": "disposable", "lake_table_ids": [lake_id]})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dataset-jobs/{dataset['id']}")
        update = {"name": purge_model["name"], "path": purge_model["path"], "lake_table_name": lake_name, "sql": "select 2::integer as id", "tests": [{"type": "not_null", "column": "id"}]}
        self.request(f"/api/workspaces/{workspace_id}/dbt/projects/{purge_project['id']}/models/{purge_model['id']}", "PATCH", update)
        run_path = f"/api/workspaces/{workspace_id}/dbt/projects/{purge_project['id']}/models/{purge_model['id']}/materializations"
        current_run = self.request(run_path, "POST", {})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dbt/materializations/{current_run['id']}")
        retain_project, _, retain_run = self.create_run(workspace_id, f"retain_{suffix}", 3)
        old_revision, old_prefix = self.pg_scalar(f"SELECT id || '|' || storage_prefix FROM dbt_project_revisions WHERE project_id='{purge_project['id']}' AND revision_number=2").split("|", 1)
        old_artifacts = f"dbt/runs/{workspace_id}/{old_run['id']}"
        retain_artifacts = f"dbt/runs/{workspace_id}/{retain_run['id']}"
        self.assertGreater(self.s3_count(old_artifacts), 0)
        self.assertGreater(self.s3_count(old_prefix), 0)
        self.assertGreater(self.s3_count(retain_artifacts), 0)
        self.compose("exec", "-T", "postgres", "sh", "-c", 'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "$1"', "psql", f"UPDATE dbt_materialization_runs SET completed_at=NOW()-INTERVAL '8 days' WHERE id='{old_run['id']}'; UPDATE dbt_project_revisions SET published_at=NOW()-INTERVAL '8 days' WHERE id='{old_revision}'; UPDATE dbt_materialization_runs SET completed_at=NOW()-INTERVAL '6 days 23 hours' WHERE id='{retain_run['id']}';")
        try:
            self.compose("up", "-d", "--force-recreate", "worker", env={"DBT_RETENTION_INTERVAL_SECONDS": "60"})
            self.wait_for_purge(old_run["id"], old_revision, retain_run["id"])
        finally:
            self.compose("up", "-d", "--force-recreate", "worker")
        self.assertEqual(self.s3_count(old_artifacts), 0)
        self.assertEqual(self.s3_count(old_prefix), 0)
        self.assertGreater(self.s3_count(retain_artifacts), 0)
        for environment in self.request(f"/api/workspaces/{workspace_id}/environments"):
            if environment["provider_type"] not in {"DUCKDB", "SQLITE"}:
                continue
            schema = f"Retention_drill_{suffix}"
            sql = f'SELECT id FROM "{schema}"."{lake_name}"' if environment["provider_type"] == "DUCKDB" else f'SELECT id FROM "{schema}__{lake_name}"'
            execution = self.request(f"/api/workspaces/{workspace_id}/environments/{environment['id']}/query", "POST", {"sql_text": sql, "purpose": "EDITOR"})
            self.wait_for_completion(f"/api/workspaces/{workspace_id}/executions/{execution['id']}")
            result = self.request(f"/api/workspaces/{workspace_id}/executions/{execution['id']}/result")
            self.assertEqual(result.get("rows"), [{"id": 2}], f"{environment['provider_type']} lost the canonical Lake table")
        print(f"retention-drill: purged run={old_run['id']} revision={old_revision}; retained run={retain_run['id']}; current run={current_run['id']}; project={retain_project['id']}")


if __name__ == "__main__":
    import unittest
    unittest.main()
