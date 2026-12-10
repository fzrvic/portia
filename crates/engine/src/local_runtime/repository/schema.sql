CREATE TABLE local_tasks (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES local_workspaces(id),
    kind TEXT NOT NULL,
    payload TEXT NOT NULL CHECK(json_valid(payload)),
    status TEXT NOT NULL CHECK(status IN ('QUEUED','PROCESSING','COMPLETED','FAILED','CANCELLED')),
    recovery_mode TEXT NOT NULL CHECK(recovery_mode IN ('RETRY_SAFE','INTERRUPT')),
    checkpoint TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(checkpoint)),
    result TEXT CHECK(result IS NULL OR json_valid(result)),
    error TEXT,
    attempts INTEGER NOT NULL DEFAULT 0,
    max_attempts INTEGER NOT NULL CHECK(max_attempts BETWEEN 1 AND 10),
    cancel_requested INTEGER NOT NULL DEFAULT 0,
    available_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX local_task_queue ON local_tasks(status, available_at, created_at);
CREATE INDEX local_task_workspace ON local_tasks(workspace_id, created_at);
-- A runner may only hold one task for a workspace, even with concurrent claimers.
CREATE UNIQUE INDEX local_task_workspace_writer ON local_tasks(workspace_id) WHERE status='PROCESSING';
