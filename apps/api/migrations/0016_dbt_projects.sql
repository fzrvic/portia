CREATE TABLE dbt_projects (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  description TEXT,
  current_revision_id UUID,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE(workspace_id, name)
);

CREATE TABLE dbt_project_revisions (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  project_id UUID NOT NULL REFERENCES dbt_projects(id) ON DELETE CASCADE,
  revision_number INTEGER NOT NULL,
  storage_prefix TEXT NOT NULL,
  status VARCHAR(20) NOT NULL DEFAULT 'DRAFT',
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  published_at TIMESTAMPTZ,
  UNIQUE(project_id, revision_number)
);

ALTER TABLE dbt_projects
  ADD CONSTRAINT dbt_projects_current_revision_fkey
  FOREIGN KEY (current_revision_id) REFERENCES dbt_project_revisions(id) ON DELETE SET NULL;

CREATE TABLE dbt_models (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  project_id UUID NOT NULL REFERENCES dbt_projects(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  path TEXT NOT NULL,
  lake_table_name VARCHAR(255) NOT NULL,
  enabled BOOLEAN NOT NULL DEFAULT TRUE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE(project_id, name),
  UNIQUE(project_id, path),
  UNIQUE(project_id, lake_table_name)
);

CREATE INDEX idx_dbt_projects_workspace ON dbt_projects(workspace_id, created_at DESC);
CREATE INDEX idx_dbt_models_project ON dbt_models(project_id, created_at DESC);
