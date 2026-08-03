ALTER TABLE dataset_import_jobs
  ADD COLUMN IF NOT EXISTS raw_asset_id UUID REFERENCES raw_assets(id) ON DELETE SET NULL;
