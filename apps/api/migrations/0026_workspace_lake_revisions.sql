ALTER TABLE lake_change_outbox ADD COLUMN lake_revision BIGINT;
UPDATE lake_change_outbox SET lake_revision = 0 WHERE lake_revision IS NULL;
ALTER TABLE lake_change_outbox ALTER COLUMN lake_revision SET NOT NULL;

CREATE TABLE workspace_lake_revisions (
  workspace_id UUID PRIMARY KEY REFERENCES workspaces(id) ON DELETE CASCADE,
  revision BIGINT NOT NULL DEFAULT 0,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
INSERT INTO workspace_lake_revisions (workspace_id)
SELECT id FROM workspaces ON CONFLICT (workspace_id) DO NOTHING;

CREATE OR REPLACE FUNCTION assign_workspace_lake_revision()
RETURNS TRIGGER AS $$
BEGIN
  INSERT INTO workspace_lake_revisions (workspace_id, revision, updated_at)
  VALUES (NEW.workspace_id, 1, NOW())
  ON CONFLICT (workspace_id) DO UPDATE
    SET revision = workspace_lake_revisions.revision + 1, updated_at = NOW();
  SELECT revision INTO NEW.lake_revision
  FROM workspace_lake_revisions WHERE workspace_id = NEW.workspace_id;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER lake_change_outbox_assign_revision
  BEFORE INSERT ON lake_change_outbox
  FOR EACH ROW EXECUTE FUNCTION assign_workspace_lake_revision();

CREATE TABLE environment_lake_refresh_state (
  environment_id UUID PRIMARY KEY REFERENCES data_environments(id) ON DELETE CASCADE,
  applied_lake_revision BIGINT NOT NULL,
  refresh_job_id UUID NOT NULL REFERENCES workspace_lake_refresh_jobs(id) ON DELETE RESTRICT,
  applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
