ALTER TABLE datasets
  ADD COLUMN IF NOT EXISTS description TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_datasets_workspace_source
  ON datasets(workspace_id, uri_or_path);
