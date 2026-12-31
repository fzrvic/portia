ALTER TABLE query_executions
  ADD COLUMN operation_attempt UUID,
  ADD COLUMN operation_heartbeat_at TIMESTAMPTZ,
  ADD COLUMN operation_lease_until TIMESTAMPTZ,
  ADD COLUMN operation_error_time_ms DOUBLE PRECISION;
