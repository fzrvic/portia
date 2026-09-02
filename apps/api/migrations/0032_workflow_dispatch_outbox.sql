CREATE TABLE workflow_dispatch_outbox (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  task_kind VARCHAR(64) NOT NULL,
  task_id UUID NOT NULL,
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  workflow_id VARCHAR(255) NOT NULL,
  schema_version INT NOT NULL DEFAULT 1,
  command_payload JSONB NOT NULL,
  status VARCHAR(32) NOT NULL DEFAULT 'PENDING',
  attempt INT NOT NULL DEFAULT 0,
  next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  leased_until TIMESTAMPTZ,
  error_message TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  CONSTRAINT uq_workflow_dispatch_task UNIQUE (task_kind, task_id)
);

CREATE INDEX idx_workflow_dispatch_pending ON workflow_dispatch_outbox (status, next_attempt_at)
  WHERE status IN ('PENDING', 'LEASED');

CREATE INDEX idx_workflow_dispatch_task_lookup ON workflow_dispatch_outbox (task_kind, task_id);
CREATE INDEX idx_workflow_dispatch_workspace ON workflow_dispatch_outbox (workspace_id);
