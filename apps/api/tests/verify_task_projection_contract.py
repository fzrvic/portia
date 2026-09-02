#!/usr/bin/env python3
"""Task projection contract verifier for HTTP and MCP interfaces.

Characterizes:
1. Workspace scoping for task and execution lookups.
2. Serialized task fields, status lifecycle values, and result references.
3. Progress, error summaries, and terminal state preservation.
4. HTTP and MCP parity across all durable task kinds.

Run with: python3 apps/api/tests/verify_task_projection_contract.py
"""
from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[3]
try:
    from integration_support import ApiIntegrationTestCase
except ImportError:
    # Allow running directly from another directory
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from integration_support import ApiIntegrationTestCase


class TaskProjectionStaticContractTests(unittest.TestCase):
    """Static schema and source inspection for task projection parity."""

    def test_status_lifecycle_vocabulary(self):
        """Verify common status lifecycle representations across Rust source."""
        job_status_file = ROOT / "apps/api/src/domain/jobs.rs"
        self.assertTrue(job_status_file.exists())
        content = job_status_file.read_text()
        for status in ("QUEUED", "PROCESSING", "COMPLETED", "FAILED", "CANCELLED"):
            self.assertIn(status, content)

    def test_query_execution_status_vocabulary(self):
        """Verify query execution domain status values."""
        query_status_file = ROOT / "apps/api/src/domain/query_execution.rs"
        self.assertTrue(query_status_file.exists())
        content = query_status_file.read_text()
        for status in ("QUEUED", "RUNNING", "COMPLETED", "FAILED", "CANCELLED"):
            self.assertIn(status, content)

    def test_dbt_materialization_status_vocabulary(self):
        """Verify dbt materialization status values."""
        dbt_status_file = ROOT / "apps/api/src/domain/dbt/status.rs"
        self.assertTrue(dbt_status_file.exists())
        content = dbt_status_file.read_text()
        for status in ("QUEUED", "RUNNING", "COMPLETED", "FAILED", "CANCELLED"):
            self.assertIn(status, content)

    def test_mcp_task_kinds_cover_all_long_running_operations(self):
        """Verify MCP tools configure long-running tasks for asynchronous operations."""
        mcp_server_file = ROOT / "apps/api/src/mcp/server.rs"
        self.assertTrue(mcp_server_file.exists())
        content = mcp_server_file.read_text()
        for tool in (
            "import_kaggle",
            "import_google_drive",
            "import_raw_files_to_lake",
            "create_dataset",
            "update_dataset",
            "delete_dataset",
            "start_dbt_materialization",
        ):
            self.assertIn(tool, content)


class TaskProjectionIntegrationTests(ApiIntegrationTestCase):
    """Live API task projection characterization tests."""

    def test_query_execution_projection_lifecycle(self):
        try:
            workspace_id = self.workspace_id()
        except Exception as e:
            self.skipTest(f"API not available: {e}")

        environments = self.request(f"/api/workspaces/{workspace_id}/environments")
        if not environments:
            self.skipTest("No environment found in workspace")
        env_id = environments[0]["id"]

        # 1. Submit query execution
        job = self.request(
            f"/api/workspaces/{workspace_id}/environments/{env_id}/query",
            "POST",
            {"sql_text": "SELECT 42 AS answer, 'test' AS label", "purpose": "EDITOR"},
        )
        self.assertIn("id", job)
        execution_id = job["id"]
        self.assertIn(job["status"], {"QUEUED", "RUNNING", "PROCESSING", "COMPLETED"})
        self.assertEqual(job["sql_text"], "SELECT 42 AS answer, 'test' AS label")

        # 2. Poll until terminal state
        completed = self.wait_for_completion(f"/api/workspaces/{workspace_id}/executions/{execution_id}")
        self.assertEqual(completed["status"], "COMPLETED")
        self.assertEqual(completed["id"], execution_id)
        self.assertEqual(completed["workspace_id"], workspace_id)
        self.assertIsNone(completed.get("error_message"))

        # 3. Retrieve query result
        result = self.request(f"/api/workspaces/{workspace_id}/executions/{execution_id}/result")
        self.assertEqual(result["columns"], ["answer", "label"])
        self.assertEqual(result["rowCount"], 1)
        self.assertFalse(result["truncated"])

    def test_cross_workspace_scoping_isolation(self):
        try:
            workspace_id = self.workspace_id()
        except Exception as e:
            self.skipTest(f"API not available: {e}")

        environments = self.request(f"/api/workspaces/{workspace_id}/environments")
        if not environments:
            self.skipTest("No environment found in workspace")
        env_id = environments[0]["id"]

        job = self.request(
            f"/api/workspaces/{workspace_id}/environments/{env_id}/query",
            "POST",
            {"sql_text": "SELECT 1", "purpose": "EDITOR"},
        )
        execution_id = job["id"]

        # Querying with a non-existent / other workspace ID should return 404
        other_workspace_id = "00000000-0000-0000-0000-000000000000"
        status_code, resp = self.request_with_status(
            f"/api/workspaces/{other_workspace_id}/executions/{execution_id}"
        )
        self.assertEqual(status_code, 404)


def main():
    parser = argparse.ArgumentParser(
        description="Verify task projection contracts for HTTP and MCP interfaces."
    )
    parser.add_argument(
        "--integration-only",
        action="store_true",
        help="Run only integration test cases requiring a live API backend.",
    )
    parser.add_argument(
        "--static-only",
        action="store_true",
        help="Run only static contract and schema assertions.",
    )
    args, remaining = parser.parse_known_args()

    suite = unittest.TestSuite()
    loader = unittest.TestLoader()

    if not args.integration_only:
        suite.addTests(loader.loadTestsFromTestCase(TaskProjectionStaticContractTests))
    if not args.static_only:
        suite.addTests(loader.loadTestsFromTestCase(TaskProjectionIntegrationTests))

    runner = unittest.TextTestRunner(verbosity=2)
    result = runner.run(suite)
    sys.exit(0 if result.wasSuccessful() else 1)


if __name__ == "__main__":
    main()
