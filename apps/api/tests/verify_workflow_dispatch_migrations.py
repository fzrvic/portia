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
            "postgres://portia:portia_password@localhost:5432/portia_db",
        )
        self.schema = f"portia_dispatch_mig_{os.getpid()}"
        self.psql(f"CREATE SCHEMA {self.schema}")

    def tearDown(self) -> None:
        if self.database_url:
            self.psql(f"DROP SCHEMA IF EXISTS {self.schema} CASCADE", check=False)

    def psql(self, sql: str, *, check: bool = True) -> str:
        if shutil.which("psql"):
            command = ["psql", "--quiet", "--set", "ON_ERROR_STOP=1", "--dbname", self.database_url]
        elif os.environ.get("PORTIA_COMPOSE_PSQL") == "1" or shutil.which("docker"):
            command = [
                "docker", "compose", "exec", "-T", "postgres",
                "psql", "--quiet", "--set", "ON_ERROR_STOP=1",
                "-U", os.environ.get("POSTGRES_USER", "portia"),
                "-d", os.environ.get("POSTGRES_DB", "portia_db"),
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
       OR to_regclass('idx_workflow_dispatch_queue_pending') IS NULL
    THEN
        RAISE EXCEPTION 'expected workflow dispatch indexes are missing';
    END IF;
END $$;
""")

    def test_0034_backfills_legacy_rows_and_enforces_routing_constraint(self) -> None:
        all_migrations = sorted(MIGRATIONS.glob("*.sql"))
        pre_0034 = [m for m in all_migrations if m.name < "0034_"]
        from_0034 = [m for m in all_migrations if m.name >= "0034_"]
        self.assertTrue(any(m.name == "0034_workflow_dispatch_routing.sql" for m in from_0034))

        for migration in pre_0034:
            self.psql(f"SET search_path TO {self.schema};\n{migration.read_text()}")

        self.psql(f"""
SET search_path TO {self.schema};
INSERT INTO users (id,email,name) VALUES ('00000000-0000-0000-0000-000000000001','migration-0034@example.com','Migration 0034');
INSERT INTO workspaces (id,user_id,name,slug) VALUES ('00000000-0000-0000-0000-000000000010','00000000-0000-0000-0000-000000000001','Migration 0034','migration-0034');

INSERT INTO workflow_dispatch_outbox (
    id, task_kind, task_id, workspace_id, workflow_id, command_payload, status, attempt, leased_until
) VALUES
(
    '00000000-0000-0000-0000-000000000101',
    'query_execution',
    '00000000-0000-0000-0000-000000001001',
    '00000000-0000-0000-0000-000000000010',
    'query-execution-00000000-0000-0000-0000-000000001001',
    '{{"sql": "SELECT 1"}}'::jsonb,
    'PENDING',
    0,
    NULL
),
(
    '00000000-0000-0000-0000-000000000102',
    'query_execution',
    '00000000-0000-0000-0000-000000001002',
    '00000000-0000-0000-0000-000000000010',
    'query-execution-00000000-0000-0000-0000-000000001002',
    '{{"sql": "SELECT 2"}}'::jsonb,
    'LEASED',
    1,
    NOW() + INTERVAL '60 seconds'
);
""")

        for migration in from_0034:
            self.psql(f"SET search_path TO {self.schema};\n{migration.read_text()}")

        self.psql(f"""
SET search_path TO {self.schema};
DO $$
DECLARE
    legacy_count integer;
BEGIN
    SELECT COUNT(*) INTO legacy_count
    FROM workflow_dispatch_outbox
    WHERE id IN (
        '00000000-0000-0000-0000-000000000101',
        '00000000-0000-0000-0000-000000000102'
    )
      AND orchestrator = 'rust'
      AND task_queue = 'portia-jobs';
    IF legacy_count <> 2 THEN
        RAISE EXCEPTION 'expected 2 legacy rows backfilled as rust/portia-jobs, got %', legacy_count;
    END IF;

    IF to_regclass('idx_workflow_dispatch_pending') IS NULL
       OR to_regclass('idx_workflow_dispatch_task_lookup') IS NULL
       OR to_regclass('idx_workflow_dispatch_workspace') IS NULL
       OR to_regclass('idx_workflow_dispatch_queue_pending') IS NULL
    THEN
        RAISE EXCEPTION 'expected workflow dispatch indexes are missing after 0034';
    END IF;
END $$;

-- Valid python row must succeed
INSERT INTO workflow_dispatch_outbox (
    id, task_kind, task_id, workspace_id, workflow_id, command_payload, orchestrator, task_queue
) VALUES (
    '00000000-0000-0000-0000-000000000103',
    'query_execution',
    '00000000-0000-0000-0000-000000001003',
    '00000000-0000-0000-0000-000000000010',
    'query-execution-00000000-0000-0000-0000-000000001003',
    '{{"sql": "SELECT 3"}}'::jsonb,
    'python',
    'portia-jobs-py-v1'
);

-- Invalid (orchestrator, task_queue) combinations must fail chk_workflow_dispatch_routing
DO $$
DECLARE
    bad_pair text[];
    bad_pairs text[][] := ARRAY[
        ARRAY['python', 'portia-jobs'],
        ARRAY['rust', 'portia-jobs-py-v1'],
        ARRAY['python', 'portia-dbt-runner'],
        ARRAY['python', '   '],
        ARRAY['other', 'portia-jobs']
    ];
    idx integer := 0;
BEGIN
    FOREACH bad_pair SLICE 1 IN ARRAY bad_pairs LOOP
        idx := idx + 1;
        BEGIN
            INSERT INTO workflow_dispatch_outbox (
                id, task_kind, task_id, workspace_id, workflow_id, command_payload, orchestrator, task_queue
            ) VALUES (
                ('00000000-0000-0000-0000-00000000020' || idx)::uuid,
                'query_execution',
                ('00000000-0000-0000-0000-00000000200' || idx)::uuid,
                '00000000-0000-0000-0000-000000000010',
                'query-execution-00000000-0000-0000-0000-00000000200' || idx,
                '{{"sql": "SELECT 0"}}'::jsonb,
                bad_pair[1],
                bad_pair[2]
            );
            RAISE EXCEPTION 'invalid route (%, %) unexpectedly succeeded', bad_pair[1], bad_pair[2];
        EXCEPTION WHEN check_violation THEN
            NULL;
        END;
    END LOOP;
END $$;
""")


if __name__ == "__main__":
    unittest.main()
