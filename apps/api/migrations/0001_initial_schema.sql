-- PostgreSQL Schema Migration for LearnSQL Workbench

-- 1. Users
CREATE TABLE IF NOT EXISTS users (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  email VARCHAR(255) NOT NULL UNIQUE,
  name VARCHAR(255) NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 2. Workspaces
CREATE TABLE IF NOT EXISTS workspaces (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  slug VARCHAR(255) NOT NULL,
  description TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 3. Query Engines
CREATE TABLE IF NOT EXISTS query_engines (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  engine_type VARCHAR(50) NOT NULL, -- e.g. 'DUCKDB_WASM', 'PRESTO'
  config JSONB NOT NULL DEFAULT '{}'::jsonb,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 4. Storages (Connected 1-to-1 or unit with Query Engine)
CREATE TABLE IF NOT EXISTS storages (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  engine_id UUID REFERENCES query_engines(id) ON DELETE SET NULL,
  name VARCHAR(255) NOT NULL,
  storage_type VARCHAR(50) NOT NULL, -- e.g. 'LOCAL_VFS', 'S3'
  config JSONB NOT NULL DEFAULT '{}'::jsonb,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 5. Datasets
CREATE TABLE IF NOT EXISTS datasets (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  storage_id UUID REFERENCES storages(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  source_type VARCHAR(50) NOT NULL, -- e.g. 'SQLITE', 'CSV'
  uri_or_path TEXT NOT NULL,
  table_count INT NOT NULL DEFAULT 0,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 6. Query Executions
CREATE TABLE IF NOT EXISTS query_executions (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  query_engine_id UUID REFERENCES query_engines(id) ON DELETE SET NULL,
  dataset_id UUID REFERENCES datasets(id) ON DELETE SET NULL,
  sql_text TEXT NOT NULL,
  status VARCHAR(50) NOT NULL DEFAULT 'RUNNING', -- e.g. 'RUNNING', 'COMPLETED', 'FAILED'
  execution_time_ms DOUBLE PRECISION,
  row_count INT,
  error_message TEXT,
  executed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 7. Data Environments (Provides Engine & Storage per Environment)
CREATE TABLE IF NOT EXISTS data_environments (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  provider_type VARCHAR(50) NOT NULL, -- 'LOCAL', 'SQLITE'
  engine_type VARCHAR(50) NOT NULL,   -- 'DUCKDB_WASM', 'SQLITE_FILE'
  storage_type VARCHAR(50) NOT NULL,  -- 'LOCAL_VFS', 'BACKEND_FILE'
  config JSONB NOT NULL DEFAULT '{}'::jsonb, -- e.g. {"db_path": "./data/sample.sqlite"}
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Indexes for high-performance telemetry & streaming queries
CREATE INDEX IF NOT EXISTS idx_workspaces_user_id ON workspaces(user_id);
CREATE INDEX IF NOT EXISTS idx_datasets_workspace_id ON datasets(workspace_id);
CREATE INDEX IF NOT EXISTS idx_data_environments_workspace_id ON data_environments(workspace_id);
CREATE INDEX IF NOT EXISTS idx_query_executions_workspace_id ON query_executions(workspace_id);
CREATE INDEX IF NOT EXISTS idx_query_executions_executed_at ON query_executions(executed_at DESC);
