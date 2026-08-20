CREATE INDEX idx_dbt_project_revisions_draft_retention
  ON dbt_project_revisions (created_at)
  WHERE storage_purged_at IS NULL
    AND status = 'DRAFT';
