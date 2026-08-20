ALTER TABLE dbt_materialization_runs
  ADD COLUMN artifacts_purged_at TIMESTAMPTZ;

ALTER TABLE dbt_project_revisions
  ADD COLUMN storage_purged_at TIMESTAMPTZ;

CREATE INDEX idx_dbt_materialization_runs_retention
  ON dbt_materialization_runs (completed_at)
  WHERE artifacts_purged_at IS NULL
    AND status IN ('COMPLETED', 'FAILED', 'CANCELLED');

CREATE INDEX idx_dbt_project_revisions_retention
  ON dbt_project_revisions (published_at)
  WHERE storage_purged_at IS NULL;
