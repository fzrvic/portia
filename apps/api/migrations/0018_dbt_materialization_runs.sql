CREATE TABLE dbt_materialization_runs (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  project_id UUID NOT NULL REFERENCES dbt_projects(id) ON DELETE CASCADE,
  revision_id UUID NOT NULL REFERENCES dbt_project_revisions(id) ON DELETE RESTRICT,
  model_id UUID NOT NULL REFERENCES dbt_models(id) ON DELETE RESTRICT,
  workflow_id TEXT NOT NULL UNIQUE,
  status VARCHAR(20) NOT NULL DEFAULT 'QUEUED',
  relation_name TEXT,
  target_database_path TEXT,
  manifest_key TEXT,
  run_results_key TEXT,
  error_message TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  started_at TIMESTAMPTZ,
  completed_at TIMESTAMPTZ
);
CREATE INDEX idx_dbt_materialization_runs_model ON dbt_materialization_runs(model_id, created_at DESC);
