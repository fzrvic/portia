CREATE TABLE lake_import_jobs (
  id UUID PRIMARY KEY,
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  workflow_id TEXT NOT NULL UNIQUE,
  raw_file_ids JSONB NOT NULL,
  table_names JSONB NOT NULL DEFAULT '{}'::jsonb,
  created_table_ids JSONB NOT NULL DEFAULT '[]'::jsonb,
  status VARCHAR(20) NOT NULL DEFAULT 'QUEUED',
  error_message TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  started_at TIMESTAMPTZ,
  completed_at TIMESTAMPTZ
);

CREATE INDEX idx_lake_import_jobs_workspace_created
  ON lake_import_jobs(workspace_id, created_at DESC);

CREATE TABLE warehouse_load_jobs (
  id UUID PRIMARY KEY,
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  environment_id UUID NOT NULL REFERENCES data_environments(id) ON DELETE CASCADE,
  warehouse_dataset_id UUID NOT NULL REFERENCES warehouse_datasets(id) ON DELETE CASCADE,
  workflow_id TEXT NOT NULL UNIQUE,
  status VARCHAR(20) NOT NULL DEFAULT 'QUEUED',
  load_id UUID REFERENCES warehouse_loads(id) ON DELETE SET NULL,
  error_message TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  started_at TIMESTAMPTZ,
  completed_at TIMESTAMPTZ
);

CREATE INDEX idx_warehouse_load_jobs_workspace_created
  ON warehouse_load_jobs(workspace_id, created_at DESC);
