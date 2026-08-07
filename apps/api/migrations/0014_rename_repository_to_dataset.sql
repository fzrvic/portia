-- Rename index
ALTER INDEX IF EXISTS idx_repository_datasets_workspace RENAME TO idx_datasets_workspace;

-- Rename tables
ALTER TABLE repository_datasets RENAME TO datasets;
ALTER TABLE repository_dataset_tables RENAME TO dataset_tables;
