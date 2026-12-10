CREATE TABLE local_dbt_projects (
 id TEXT PRIMARY KEY,
 workspace_id TEXT NOT NULL REFERENCES local_workspaces(id),
 name TEXT NOT NULL,
 latest_revision_id TEXT,
 created_at INTEGER NOT NULL,
 UNIQUE(workspace_id,name COLLATE NOCASE)
);
CREATE TABLE local_dbt_revisions (
 id TEXT PRIMARY KEY,
 project_id TEXT NOT NULL REFERENCES local_dbt_projects(id),
 models TEXT NOT NULL CHECK(json_valid(models)),
 created_at INTEGER NOT NULL
);
CREATE INDEX local_dbt_revision_project ON local_dbt_revisions(project_id,created_at);
