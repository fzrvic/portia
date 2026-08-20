#!/usr/bin/env bash
# Applies the full schema sequence in an isolated PostgreSQL schema, then checks
# the dbt migrations' active-run and retention invariants.
set -euo pipefail

: "${DATABASE_URL:?DATABASE_URL must point to a disposable PostgreSQL database}"
command -v psql >/dev/null || { echo "psql is required" >&2; exit 1; }

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
migrations_dir="$repo_root/apps/api/migrations"
schema="learnsql_dbt_migration_test_$$"

cleanup() {
  psql --quiet --dbname "$DATABASE_URL" --command "DROP SCHEMA IF EXISTS $schema CASCADE" >/dev/null || true
}
trap cleanup EXIT

psql --quiet --set ON_ERROR_STOP=1 --dbname "$DATABASE_URL" --command "CREATE SCHEMA $schema"
for migration in "$migrations_dir"/*.sql; do
  psql --quiet --set ON_ERROR_STOP=1 --dbname "$DATABASE_URL" \
    --command "SET search_path TO $schema" --file "$migration"
done

psql --set ON_ERROR_STOP=1 --dbname "$DATABASE_URL" <<SQL
SET search_path TO $schema;

INSERT INTO users (id, email, name)
VALUES ('00000000-0000-0000-0000-000000000001', 'migration-test@example.com', 'Migration Test');
INSERT INTO workspaces (id, user_id, name, slug)
VALUES ('00000000-0000-0000-0000-000000000010', '00000000-0000-0000-0000-000000000001', 'Migration Test', 'migration-test');
INSERT INTO dbt_projects (id, workspace_id, name)
VALUES ('00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000010', 'analytics');
INSERT INTO dbt_project_revisions (id, project_id, revision_number, storage_prefix, status, published_at)
VALUES ('00000000-0000-0000-0000-000000000030', '00000000-0000-0000-0000-000000000020', 1, 'dbt/projects/test', 'PUBLISHED', NOW());
UPDATE dbt_projects SET current_revision_id = '00000000-0000-0000-0000-000000000030'
WHERE id = '00000000-0000-0000-0000-000000000020';
INSERT INTO dbt_models (id, project_id, revision_id, name, path, lake_table_name)
VALUES
  ('00000000-0000-0000-0000-000000000040', '00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000030', 'orders', 'models/orders.sql', 'orders'),
  ('00000000-0000-0000-0000-000000000041', '00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000030', 'customers', 'models/customers.sql', 'customers');
INSERT INTO dbt_materialization_runs (id, workspace_id, project_id, revision_id, model_id, workflow_id, status)
VALUES ('00000000-0000-0000-0000-000000000050', '00000000-0000-0000-0000-000000000010', '00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000030', '00000000-0000-0000-0000-000000000040', 'migration-test-1', 'QUEUED');

DO \$\$
BEGIN
  INSERT INTO dbt_materialization_runs (id, workspace_id, project_id, revision_id, model_id, workflow_id, status)
  VALUES ('00000000-0000-0000-0000-000000000051', '00000000-0000-0000-0000-000000000010', '00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000030', '00000000-0000-0000-0000-000000000041', 'migration-test-2', 'RUNNING');
  RAISE EXCEPTION 'second active workspace run unexpectedly succeeded';
EXCEPTION WHEN unique_violation THEN NULL;
END \$\$;

DO \$\$
BEGIN
  IF to_regclass('idx_dbt_materialization_runs_retention') IS NULL
     OR to_regclass('idx_dbt_project_revisions_retention') IS NULL
     OR to_regclass('idx_dbt_project_revisions_draft_retention') IS NULL
     OR to_regclass('uq_dbt_materialization_one_active_per_workspace') IS NULL THEN
    RAISE EXCEPTION 'expected dbt retention or active-run index is missing';
  END IF;
  IF NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_schema = current_schema() AND table_name = 'dbt_materialization_runs' AND column_name = 'artifacts_purged_at'
  ) OR NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_schema = current_schema() AND table_name = 'dbt_project_revisions' AND column_name = 'storage_purged_at'
  ) THEN
    RAISE EXCEPTION 'expected dbt retention lifecycle columns are missing';
  END IF;
END \$\$;
SQL

echo "dbt migration contract passed"
