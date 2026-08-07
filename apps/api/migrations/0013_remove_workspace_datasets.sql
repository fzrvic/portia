-- Remove foreign key constraint on query_executions pointing to datasets
ALTER TABLE query_executions DROP CONSTRAINT IF EXISTS query_executions_dataset_id_fkey;
ALTER TABLE query_executions DROP COLUMN IF EXISTS dataset_id;

-- Remove foreign key constraint on dataset_import_jobs pointing to datasets
ALTER TABLE dataset_import_jobs DROP CONSTRAINT IF EXISTS dataset_import_jobs_dataset_id_fkey;
ALTER TABLE dataset_import_jobs DROP COLUMN IF EXISTS dataset_id;

-- Drop datasets table
DROP TABLE IF EXISTS datasets;
