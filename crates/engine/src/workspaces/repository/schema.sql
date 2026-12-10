CREATE TABLE local_workspaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK(length(trim(name)) BETWEEN 1 AND 255),
    state TEXT NOT NULL CHECK(state IN ('PROVISIONING','READY','FAILED')),
    error TEXT,
    created_at INTEGER NOT NULL
);
