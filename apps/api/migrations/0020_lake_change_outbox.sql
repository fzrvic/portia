CREATE TABLE lake_change_outbox (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  lake_table_id UUID NOT NULL REFERENCES lake_tables(id) ON DELETE CASCADE,
  change_type VARCHAR(30) NOT NULL,
  producer_type VARCHAR(20) NOT NULL,
  producer_id UUID,
  producer_revision_id UUID,
  materialization_run_id UUID REFERENCES dbt_materialization_runs(id) ON DELETE SET NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  dispatched_at TIMESTAMPTZ
);
CREATE INDEX idx_lake_change_outbox_pending ON lake_change_outbox(workspace_id, created_at) WHERE dispatched_at IS NULL;
