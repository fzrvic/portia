-- Migration: Create google_drive_import_jobs table
CREATE TABLE IF NOT EXISTS google_drive_import_jobs (
  id UUID PRIMARY KEY,
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  raw_asset_id UUID REFERENCES raw_assets(id) ON DELETE SET NULL,
  status VARCHAR(20) NOT NULL DEFAULT 'QUEUED',
  file_id TEXT NOT NULL,
  file_name TEXT NOT NULL,
  display_name VARCHAR(255) NOT NULL,
  description TEXT,
  source_metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
  bytes_downloaded BIGINT NOT NULL DEFAULT 0,
  max_bytes BIGINT NOT NULL,
  error_message TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  started_at TIMESTAMPTZ,
  completed_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_google_drive_import_jobs_workspace_created
  ON google_drive_import_jobs(workspace_id, created_at DESC);
