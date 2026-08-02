UPDATE query_engines
SET
  name = CASE
    WHEN name = 'Local DuckDB WASM Engine' THEN 'Backend DuckDB Engine'
    ELSE name
  END,
  engine_type = 'DUCKDB',
  config = (config - 'version') || '{"execution":"backend"}'::jsonb
WHERE engine_type = 'DUCKDB_WASM';

UPDATE storages
SET
  name = CASE
    WHEN name = 'In-Browser VFS Storage' THEN 'Backend File Storage'
    ELSE name
  END,
  storage_type = 'BACKEND_FILE',
  config = (config - 'type') || '{"type":"filesystem"}'::jsonb
WHERE storage_type = 'LOCAL_VFS';

COMMENT ON COLUMN query_engines.engine_type IS 'Backend query engine type, for example DUCKDB';
COMMENT ON COLUMN storages.storage_type IS 'Backend storage type, for example BACKEND_FILE or S3';
COMMENT ON COLUMN data_environments.provider_type IS 'Remote provider type: DUCKDB or SQLITE';
COMMENT ON COLUMN data_environments.engine_type IS 'Remote engine type: DUCKDB_FILE or SQLITE_FILE';
COMMENT ON COLUMN data_environments.storage_type IS 'Remote storage type, normally BACKEND_FILE';
