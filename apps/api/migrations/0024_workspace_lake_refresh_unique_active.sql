WITH ranked AS (
  SELECT id,
         row_number() OVER (PARTITION BY workspace_id ORDER BY created_at DESC, id DESC) AS position
  FROM workspace_lake_refresh_jobs
  WHERE status IN ('QUEUED', 'RUNNING')
)
UPDATE workspace_lake_refresh_jobs
SET status = 'FAILED',
    error_message = 'Superseded by a newer active workspace refresh during migration',
    completed_at = NOW()
WHERE id IN (SELECT id FROM ranked WHERE position > 1);

DROP INDEX idx_workspace_lake_refresh_jobs_active;
CREATE UNIQUE INDEX idx_workspace_lake_refresh_jobs_active
  ON workspace_lake_refresh_jobs(workspace_id)
  WHERE status IN ('QUEUED', 'RUNNING');
