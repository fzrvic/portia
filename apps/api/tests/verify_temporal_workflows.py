#!/usr/bin/env python3
"""Compose smoke test proving the query workflow is registered in Temporal."""
from __future__ import annotations

import tempfile
import time
from pathlib import Path

from integration_support import ApiIntegrationTestCase


class TemporalWorkflowTests(ApiIntegrationTestCase):
    def assert_workflow(self, workflow_id: str) -> None:
        self.compose("exec", "-T", "temporal", "temporal", "--address", "temporal:7233", "workflow", "describe", "--workflow-id", workflow_id)

    def test_api_jobs_are_backed_by_temporal_workflows(self) -> None:
        workspace_id = self.workspace_id()
        environment_id = self.request(f"/api/workspaces/{workspace_id}/environments")[0]["id"]
        self.compose("exec", "-T", "temporal", "temporal", "--address", "temporal:7233", "operator", "cluster", "health")
        suffix = str(time.time_ns())
        job = self.request(f"/api/workspaces/{workspace_id}/environments/{environment_id}/query", "POST", {"sql_text": "SELECT 1 AS temporal_test", "purpose": "EDITOR"})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/executions/{job['id']}")
        self.assert_workflow(f"query-execution-{job['id']}")
        with tempfile.NamedTemporaryFile("w", suffix=".csv") as fixture:
            fixture.write("id,name\n1,temporal\n")
            fixture.flush()
            asset = self.upload(f"/api/workspaces/{workspace_id}/raw", Path(fixture.name), {"name": f"Temporal verification {suffix}"})
        raw_file_id = self.request(f"/api/workspaces/{workspace_id}/raw/{asset['id']}/files")[0]["id"]
        lake = self.request(f"/api/workspaces/{workspace_id}/lake/imports", "POST", {"raw_file_ids": [raw_file_id], "table_names": {raw_file_id: f"temporal_verify_{suffix}"}})
        complete = self.wait_for_completion(f"/api/workspaces/{workspace_id}/lake/imports/{lake['id']}")
        self.assert_workflow(f"lake-import-{lake['id']}")
        dataset = self.request(f"/api/workspaces/{workspace_id}/datasets", "POST", {"name": f"Temporal verification {suffix}", "description": "Temporal workflow smoke test", "lake_table_ids": [complete["created_table_ids"][0]]})
        self.wait_for_completion(f"/api/workspaces/{workspace_id}/dataset-jobs/{dataset['id']}")
        self.assert_workflow(f"dataset-reconciliation-{dataset['id']}")


if __name__ == "__main__":
    import unittest
    unittest.main()
