ALTER TABLE datasets
  ADD COLUMN IF NOT EXISTS source_metadata JSONB NOT NULL DEFAULT '{}'::jsonb;

CREATE TABLE IF NOT EXISTS dataset_import_jobs (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  dataset_id UUID REFERENCES datasets(id) ON DELETE SET NULL,
  status VARCHAR(20) NOT NULL,
  dataset_ref TEXT NOT NULL,
  file_name TEXT NOT NULL,
  display_name VARCHAR(255) NOT NULL,
  description TEXT,
  source_metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
  bytes_downloaded BIGINT NOT NULL DEFAULT 0,
  max_bytes BIGINT NOT NULL,
  terms_acknowledged_at TIMESTAMPTZ NOT NULL,
  error_message TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  started_at TIMESTAMPTZ,
  completed_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_dataset_import_jobs_workspace_created
  ON dataset_import_jobs(workspace_id, created_at DESC);
