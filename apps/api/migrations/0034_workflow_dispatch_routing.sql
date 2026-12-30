ALTER TABLE workflow_dispatch_outbox
  ADD COLUMN orchestrator VARCHAR(32) NOT NULL DEFAULT 'rust',
  ADD COLUMN task_queue VARCHAR(128) NOT NULL DEFAULT 'portia-jobs',
  ADD CONSTRAINT chk_workflow_dispatch_routing CHECK (
    (orchestrator = 'rust' AND task_queue = 'portia-jobs')
    OR (
      orchestrator = 'python'
      AND btrim(task_queue) <> ''
      AND task_queue <> 'portia-jobs'
      AND task_queue <> 'portia-dbt-runner'
    )
  );

CREATE INDEX idx_workflow_dispatch_queue_pending
  ON workflow_dispatch_outbox (task_queue, status, next_attempt_at, created_at)
  WHERE status IN ('PENDING', 'LEASED');
