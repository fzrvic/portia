CREATE TABLE local_datasets (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES local_workspaces(id),
    name TEXT NOT NULL COLLATE NOCASE,
    revision INTEGER NOT NULL CHECK(revision>0),
    table_ids TEXT NOT NULL,
    UNIQUE(workspace_id,name)
);
CREATE TABLE local_query_environments (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES local_workspaces(id),
    name TEXT NOT NULL COLLATE NOCASE,
    revision INTEGER NOT NULL CHECK(revision>0),
    dataset_ids TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('PENDING','READY','FAILED')),
    applied_source_revision INTEGER,
    applied_snapshot_id INTEGER,
    error TEXT,
    UNIQUE(workspace_id,name)
);
CREATE TABLE local_dataset_receipts (
    task_id TEXT PRIMARY KEY REFERENCES local_tasks(id),
    workspace_id TEXT NOT NULL REFERENCES local_workspaces(id),
    result TEXT NOT NULL
);
