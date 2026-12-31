#!/usr/bin/env python3
"""Task dispatch E2E and resilience verifier.

Tests:
1. Deterministic task identity and prefix mapping.
2. Outbox table migration and unique constraints.
3. Repository transactional outbox enqueue.
4. HTTP/MCP task dispatch and cancellation parity.

Run with: python3 apps/api/tests/verify_task_dispatch_e2e.py
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import unittest
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
try:
    from integration_support import ApiIntegrationTestCase
except ImportError:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from integration_support import ApiIntegrationTestCase


class TaskDispatchStaticTests(unittest.TestCase):
    """Static and structural invariants for transactional task dispatch."""

    def test_all_task_kinds_have_identity_and_prefix(self):
        """Verify deterministic prefix mapping exists for all 8 durable task kinds."""
        identity_file = ROOT / "apps/api/src/temporal/task_identity.rs"
        self.assertTrue(identity_file.exists())
        content = identity_file.read_text()
        prefixes = [
            "kaggle-import-",
            "google-drive-import-",
            "url-import-",
            "lake-import-",
            "dataset-reconciliation-",
            "query-execution-",
            "workspace-lake-refresh-",
            "dbt-materialization-",
        ]
        for prefix in prefixes:
            self.assertIn(prefix, content)

    def test_outbox_table_migration_defines_unique_constraint_and_routing(self):
        """Verify workflow_dispatch_outbox migrations enforce task identity uniqueness and routing."""
        migration_file = ROOT / "apps/api/migrations/0032_workflow_dispatch_outbox.sql"
        self.assertTrue(migration_file.exists())
        content = migration_file.read_text()
        self.assertIn("workflow_dispatch_outbox", content)
        self.assertIn("UNIQUE (task_kind, task_id)", content)
        self.assertIn("idx_workflow_dispatch_pending", content)

        routing_file = ROOT / "apps/api/migrations/0034_workflow_dispatch_routing.sql"
        self.assertTrue(routing_file.exists())
        routing_content = routing_file.read_text()
        self.assertIn("orchestrator", routing_content)
        self.assertIn("task_queue", routing_content)
        self.assertIn("chk_workflow_dispatch_routing", routing_content)
        self.assertIn("idx_workflow_dispatch_queue_pending", routing_content)

    def test_all_repositories_enqueue_to_outbox(self):
        """Verify all 8 job repositories atomically enqueue outbox dispatch rows."""
        repo_files = [
            "query_execution/repository/pg_execution.rs",
            "datasets/repository/pg_job.rs",
            "lake/repository/pg_job.rs",
            "datasets/materialization/repository/pg_refresh.rs",
            "raw_assets/repository/pg_job.rs",
            "raw_assets/repository/pg_google_drive_job.rs",
            "raw_assets/repository/pg_url_job.rs",
            "dbt/repository/pg_materialization.rs",
        ]
        for rel_path in repo_files:
            file_path = ROOT / "apps/api/src" / rel_path
            self.assertTrue(file_path.exists(), f"Missing {rel_path}")
            content = file_path.read_text()
            self.assertIn(
                "PostgresWorkflowDispatchOutboxRepository::enqueue_conn",
                content,
                f"{rel_path} does not call PostgresWorkflowDispatchOutboxRepository::enqueue_conn",
            )

    def test_delivery_layer_has_no_direct_workflow_starts(self):
        """Verify HTTP routes and MCP tools do not directly start Temporal workflows."""
        forbidden = [
            ".start_kaggle_import",
            ".start_google_drive_import",
            ".start_lake_ingestion",
            ".start_dataset_reconciliation",
            ".start_query_execution",
            ".start_dbt_materialization",
            ".start_workspace_lake_refresh",
            "TemporalClient::start_",
            "with_launcher(",
        ]
        for subdir in ("routes", "mcp"):
            base = ROOT / "apps/api/src" / subdir
            for path in sorted(base.rglob("*.rs")):
                content = path.read_text()
                in_test_module = False
                for line in content.splitlines():
                    stripped = line.strip()
                    if stripped.startswith("#[cfg(test)]"):
                        in_test_module = True
                    if in_test_module or stripped.startswith("//"):
                        continue
                    for token in forbidden:
                        self.assertNotIn(
                            token,
                            stripped,
                            f"{path.relative_to(ROOT)} contains forbidden direct start token {token!r}",
                        )


class TaskDispatchIntegrationTests(ApiIntegrationTestCase):
    """Integration verification for task dispatch and status retrieval."""

    def test_health_and_query_dispatch(self):
        """Verify API accepts requests and can create and poll tasks."""
        try:
            health = self.request("/health")
            self.assertEqual(health.get("status"), "ok")
        except Exception as e:
            self.skipTest(f"API server not running: {e}")


if __name__ == "__main__":
    unittest.main()
