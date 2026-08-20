ALTER TABLE lake_change_outbox ADD COLUMN claimed_at TIMESTAMPTZ;
ALTER TABLE lake_change_outbox ADD COLUMN claim_token UUID;
CREATE INDEX idx_lake_change_outbox_claimable ON lake_change_outbox(workspace_id, created_at) WHERE dispatched_at IS NULL;
