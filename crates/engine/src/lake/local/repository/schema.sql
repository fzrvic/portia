CREATE TABLE local_catalogs (
    workspace_id TEXT PRIMARY KEY REFERENCES local_workspaces(id),
    publication TEXT,
    pending INTEGER NOT NULL DEFAULT 1 CHECK(pending IN (0,1)),
    error TEXT
);
