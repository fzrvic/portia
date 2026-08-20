ALTER TABLE lake_tables ALTER COLUMN raw_file_id DROP NOT NULL;

CREATE TABLE lake_table_origins (
  lake_table_id UUID PRIMARY KEY REFERENCES lake_tables(id) ON DELETE CASCADE,
  producer_type VARCHAR(20) NOT NULL,
  producer_id UUID,
  producer_revision_id UUID,
  materialization_run_id UUID REFERENCES dbt_materialization_runs(id) ON DELETE RESTRICT,
  source_relation TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  CHECK (producer_type IN ('RAW_FILE', 'QUERY', 'DBT_MODEL')),
  CHECK (
    (producer_type = 'DBT_MODEL' AND producer_id IS NOT NULL AND producer_revision_id IS NOT NULL AND materialization_run_id IS NOT NULL)
    OR (producer_type IN ('RAW_FILE', 'QUERY'))
  )
);

INSERT INTO lake_table_origins (lake_table_id, producer_type, producer_id, source_relation)
SELECT id, CASE WHEN raw_file_id IS NULL THEN 'QUERY' ELSE 'RAW_FILE' END, raw_file_id, source_table_name
FROM lake_tables;

CREATE INDEX idx_lake_table_origins_producer ON lake_table_origins(producer_type, producer_id);
