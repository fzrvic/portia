ALTER TABLE workflow_dispatch_outbox
    ADD COLUMN lease_owner UUID,
    ADD COLUMN temporal_run_id UUID,
    ADD COLUMN reconciled_at TIMESTAMPTZ,
    ADD COLUMN workflow_closed_at TIMESTAMPTZ;

CREATE INDEX idx_workflow_dispatch_python_reconcile
    ON workflow_dispatch_outbox (task_queue, reconciled_at NULLS FIRST, created_at, id)
    WHERE orchestrator = 'python' AND status = 'ACKNOWLEDGED' AND temporal_run_id IS NOT NULL
      AND workflow_closed_at IS NULL;
