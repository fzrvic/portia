#!/usr/bin/env python3
"""Apply dbt migrations in an isolated schema and assert their invariants."""
from __future__ import annotations

import os
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
MIGRATIONS = ROOT / "apps/api/migrations"


class DbtMigrationContractTests(unittest.TestCase):
    def setUp(self) -> None:
        self.database_url = os.environ.get("DATABASE_URL")
        if not self.database_url:
            self.skipTest("DATABASE_URL must point to a disposable PostgreSQL database")
        self.schema = f"learnsql_dbt_migration_test_{os.getpid()}"
        self.psql(f"CREATE SCHEMA {self.schema}")

    def tearDown(self) -> None:
        if self.database_url:
            self.psql(f"DROP SCHEMA IF EXISTS {self.schema} CASCADE", check=False)

    def psql(self, sql: str, *, check: bool = True) -> None:
        if shutil.which("psql"):
            command = ["psql", "--quiet", "--set", "ON_ERROR_STOP=1", "--dbname", self.database_url]
        elif os.environ.get("LEARNSQL_COMPOSE_PSQL") == "1":
            command = ["docker", "compose", "exec", "-T", "postgres", "psql", "--quiet", "--set", "ON_ERROR_STOP=1", "-U", os.environ.get("POSTGRES_USER", "learnsql"), "-d", os.environ.get("POSTGRES_DB", "learnsql_db")]
        else:
            self.fail("psql is required; set LEARNSQL_COMPOSE_PSQL=1 to use the local Compose PostgreSQL service")
        result = subprocess.run(command, input=sql, text=True, capture_output=True)
        if check and result.returncode:
            self.fail(result.stderr)

    def test_schema_enforces_active_run_and_retention_contracts(self) -> None:
        for migration in sorted(MIGRATIONS.glob("*.sql")):
            self.psql(f"SET search_path TO {self.schema};\n{migration.read_text()}")
        self.psql(f"""
SET search_path TO {self.schema};
INSERT INTO users (id,email,name) VALUES ('00000000-0000-0000-0000-000000000001','migration-test@example.com','Migration Test');
INSERT INTO workspaces (id,user_id,name,slug) VALUES ('00000000-0000-0000-0000-000000000010','00000000-0000-0000-0000-000000000001','Migration Test','migration-test');
INSERT INTO dbt_projects (id,workspace_id,name) VALUES ('00000000-0000-0000-0000-000000000020','00000000-0000-0000-0000-000000000010','analytics');
INSERT INTO dbt_project_revisions (id,project_id,revision_number,storage_prefix,status,published_at) VALUES ('00000000-0000-0000-0000-000000000030','00000000-0000-0000-0000-000000000020',1,'dbt/projects/test','PUBLISHED',NOW());
UPDATE dbt_projects SET current_revision_id='00000000-0000-0000-0000-000000000030' WHERE id='00000000-0000-0000-0000-000000000020';
INSERT INTO dbt_models (id,project_id,revision_id,name,path,lake_table_name) VALUES ('00000000-0000-0000-0000-000000000040','00000000-0000-0000-0000-000000000020','00000000-0000-0000-0000-000000000030','orders','models/orders.sql','orders'),('00000000-0000-0000-0000-000000000041','00000000-0000-0000-0000-000000000020','00000000-0000-0000-0000-000000000030','customers','models/customers.sql','customers');
INSERT INTO dbt_materialization_runs (id,workspace_id,project_id,revision_id,model_id,workflow_id,status) VALUES ('00000000-0000-0000-0000-000000000050','00000000-0000-0000-0000-000000000010','00000000-0000-0000-0000-000000000020','00000000-0000-0000-0000-000000000030','00000000-0000-0000-0000-000000000040','migration-test-1','QUEUED');
DO $$ BEGIN INSERT INTO dbt_materialization_runs (id,workspace_id,project_id,revision_id,model_id,workflow_id,status) VALUES ('00000000-0000-0000-0000-000000000051','00000000-0000-0000-0000-000000000010','00000000-0000-0000-0000-000000000020','00000000-0000-0000-0000-000000000030','00000000-0000-0000-0000-000000000041','migration-test-2','RUNNING'); RAISE EXCEPTION 'second active workspace run unexpectedly succeeded'; EXCEPTION WHEN unique_violation THEN NULL; END $$;
DO $$ BEGIN
 IF to_regclass('idx_dbt_materialization_runs_retention') IS NULL OR to_regclass('idx_dbt_project_revisions_retention') IS NULL OR to_regclass('idx_dbt_project_revisions_draft_retention') IS NULL OR to_regclass('uq_dbt_materialization_one_active_per_workspace') IS NULL THEN RAISE EXCEPTION 'expected dbt retention or active-run index is missing'; END IF;
 IF NOT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='dbt_materialization_runs' AND column_name='artifacts_purged_at') OR NOT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='dbt_project_revisions' AND column_name='storage_purged_at') THEN RAISE EXCEPTION 'expected dbt retention lifecycle columns are missing'; END IF;
END $$;
""")


if __name__ == "__main__":
    unittest.main()
