-- Repository datasets are committed only after their physical environment
-- databases have been reconciled. Legacy warehouse snapshots are deliberately
-- discarded; raw assets, lake tables, workspaces, and environments remain.
DROP TABLE IF EXISTS warehouse_load_jobs;
DROP TABLE IF EXISTS warehouse_loads;
DROP TABLE IF EXISTS warehouse_datasets;

CREATE TABLE repository_datasets (
  id UUID PRIMARY KEY,
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  description TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE (workspace_id, name)
);
CREATE TABLE repository_dataset_tables (
  dataset_id UUID NOT NULL REFERENCES repository_datasets(id) ON DELETE CASCADE,
  lake_table_id UUID NOT NULL REFERENCES lake_tables(id) ON DELETE RESTRICT,
  PRIMARY KEY (dataset_id, lake_table_id)
);
CREATE TABLE dataset_reconciliation_jobs (
  id UUID PRIMARY KEY,
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  dataset_id UUID NOT NULL,
  operation VARCHAR(10) NOT NULL CHECK (operation IN ('CREATE','UPDATE','DELETE')),
  requested_name VARCHAR(255),
  requested_description TEXT,
  requested_table_ids JSONB NOT NULL DEFAULT '[]'::jsonb,
  workflow_id TEXT NOT NULL UNIQUE,
  status VARCHAR(20) NOT NULL DEFAULT 'QUEUED',
  error_message TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  started_at TIMESTAMPTZ,
  completed_at TIMESTAMPTZ
);
CREATE INDEX idx_repository_datasets_workspace ON repository_datasets(workspace_id, created_at DESC);
CREATE INDEX idx_dataset_reconciliation_jobs_workspace ON dataset_reconciliation_jobs(workspace_id, created_at DESC);

-- Remove historical active/snapshot selection and force each environment to
-- receive one stable database path during startup/reconciliation.
UPDATE data_environments SET config = config
  - 'active_dataset_id' - 'active_dataset_name'
  - 'active_warehouse_id' - 'active_warehouse_dataset_id'
  - 'active_warehouse_load_id' - 'active_warehouse_name'
  - 'db_path';
