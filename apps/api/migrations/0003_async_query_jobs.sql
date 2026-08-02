ALTER TABLE query_executions
  ADD COLUMN environment_id UUID REFERENCES data_environments(id) ON DELETE SET NULL,
  ADD COLUMN environment_provider VARCHAR(20),
  ADD COLUMN environment_db_path TEXT,
  ADD COLUMN purpose VARCHAR(20) NOT NULL DEFAULT 'EDITOR',
  ADD COLUMN result JSONB,
  ADD COLUMN cancel_requested BOOLEAN NOT NULL DEFAULT FALSE,
  ADD COLUMN started_at TIMESTAMPTZ,
  ADD COLUMN completed_at TIMESTAMPTZ;

CREATE INDEX idx_query_executions_status
  ON query_executions(status, executed_at);
