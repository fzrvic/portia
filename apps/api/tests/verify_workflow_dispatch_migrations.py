#!/usr/bin/env python3
"""Apply workflow dispatch outbox migrations and assert table constraints and indices."""
from __future__ import annotations

import os
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
MIGRATIONS = ROOT / "apps/api/migrations"


class WorkflowDispatchMigrationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.database_url = os.environ.get(
            "DATABASE_URL",
            "postgres://learnsql:learnsql_password@localhost:5432/learnsql_db",
        )
        self.schema = f"learnsql_dispatch_mig_{os.getpid()}"
        self.psql(f"CREATE SCHEMA {self.schema}")

    def tearDown(self) -> None:
        if self.database_url:
            self.psql(f"DROP SCHEMA IF EXISTS {self.schema} CASCADE", check=False)

    def psql(self, sql: str, *, check: bool = True) -> str:
        if shutil.which("psql"):
            command = ["psql", "--quiet", "--set", "ON_ERROR_STOP=1", "--dbname", self.database_url]
        elif os.environ.get("LEARNSQL_COMPOSE_PSQL") == "1" or shutil.which("docker"):
            command = [
                "docker", "compose", "exec", "-T", "postgres",
                "psql", "--quiet", "--set", "ON_ERROR_STOP=1",
                "-U", os.environ.get("POSTGRES_USER", "learnsql"),
                "-d", os.environ.get("POSTGRES_DB", "learnsql_db"),
            ]
        else:
            self.fail("psql or docker compose is required")
        result = subprocess.run(command, input=sql, text=True, capture_output=True)
        if check and result.returncode:
            self.fail(f"SQL failed:\n{result.stderr}\nInput SQL:\n{sql}")
        return result.stdout

    def test_schema_creates_workflow_dispatch_outbox_with_idempotency_and_indices(self) -> None:
        for migration in sorted(MIGRATIONS.glob("*.sql")):
            self.psql(f"SET search_path TO {self.schema};\n{migration.read_text()}")

        self.psql(f"""
SET search_path TO {self.schema};
INSERT INTO users (id,email,name) VALUES ('00000000-0000-0000-0000-000000000001','migration-test@example.com','Migration Test');
INSERT INTO workspaces (id,user_id,name,slug) VALUES ('00000000-0000-0000-0000-000000000010','00000000-0000-0000-0000-000000000001','Migration Test','migration-test');

-- Enqueue first dispatch outbox row
INSERT INTO workflow_dispatch_outbox (
    id, task_kind, task_id, workspace_id, workflow_id, command_payload
) VALUES (
    '00000000-0000-0000-0000-000000000001',
    'query_execution',
    '00000000-0000-0000-0000-000000000100',
    '00000000-0000-0000-0000-000000000010',
    'query-execution-00000000-0000-0000-0000-000000000100',
    '{{"sql": "SELECT 1"}}'::jsonb
);

-- Idempotency check: duplicate (task_kind, task_id) must fail with unique_violation
DO $$
BEGIN
    INSERT INTO workflow_dispatch_outbox (
        id, task_kind, task_id, workspace_id, workflow_id, command_payload
    ) VALUES (
        '00000000-0000-0000-0000-000000000002',
        'query_execution',
        '00000000-0000-0000-0000-000000000100',
        '00000000-0000-0000-0000-000000000010',
        'query-execution-00000000-0000-0000-0000-000000000100',
        '{{"sql": "SELECT 2"}}'::jsonb
    );
    RAISE EXCEPTION 'duplicate dispatch row unexpectedly succeeded';
EXCEPTION WHEN unique_violation THEN
    NULL;
END $$;

-- Verify required indexes exist
DO $$
BEGIN
    IF to_regclass('idx_workflow_dispatch_pending') IS NULL
       OR to_regclass('idx_workflow_dispatch_task_lookup') IS NULL
       OR to_regclass('idx_workflow_dispatch_workspace') IS NULL
    THEN
        RAISE EXCEPTION 'expected workflow dispatch indexes are missing';
    END IF;
END $$;
""")


if __name__ == "__main__":
    unittest.main()
