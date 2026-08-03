-- Repository v2 is intentionally a clean break from the previous SQLite-only
-- dataset registry. Existing runtime files are no longer referenced.
DELETE FROM dataset_import_jobs;
DELETE FROM datasets;

CREATE TABLE raw_assets (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  description TEXT,
  source_type VARCHAR(50) NOT NULL,
  original_path TEXT NOT NULL,
  metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE raw_files (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  raw_asset_id UUID NOT NULL REFERENCES raw_assets(id) ON DELETE CASCADE,
  relative_path TEXT NOT NULL,
  format VARCHAR(20) NOT NULL,
  size_bytes BIGINT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE(raw_asset_id, relative_path)
);

CREATE TABLE lake_tables (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  raw_file_id UUID NOT NULL REFERENCES raw_files(id) ON DELETE RESTRICT,
  source_table_name VARCHAR(255),
  name VARCHAR(255) NOT NULL,
  row_count BIGINT NOT NULL DEFAULT 0,
  schema_json JSONB NOT NULL DEFAULT '[]'::jsonb,
  status VARCHAR(20) NOT NULL DEFAULT 'READY',
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE(workspace_id, name)
);

CREATE TABLE warehouse_snapshots (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  environment_id UUID NOT NULL REFERENCES data_environments(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  provider_type VARCHAR(20) NOT NULL,
  file_path TEXT NOT NULL,
  table_ids JSONB NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_raw_assets_workspace ON raw_assets(workspace_id, created_at DESC);
CREATE INDEX idx_raw_files_asset ON raw_files(raw_asset_id);
CREATE INDEX idx_lake_tables_workspace ON lake_tables(workspace_id, created_at DESC);
CREATE INDEX idx_warehouse_environment ON warehouse_snapshots(environment_id, created_at DESC);
