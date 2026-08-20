WITH ranked_active_runs AS (
  SELECT id,
         ROW_NUMBER() OVER (
           PARTITION BY workspace_id
           ORDER BY created_at DESC, id DESC
         ) AS position
  FROM dbt_materialization_runs
  WHERE status IN ('QUEUED', 'RUNNING')
)
UPDATE dbt_materialization_runs run
SET status = 'FAILED',
    error_message = 'superseded while applying one-active-materialization-per-workspace policy',
    completed_at = NOW()
FROM ranked_active_runs ranked
WHERE run.id = ranked.id
  AND ranked.position > 1;

CREATE UNIQUE INDEX uq_dbt_materialization_one_active_per_workspace
  ON dbt_materialization_runs (workspace_id)
  WHERE status IN ('QUEUED', 'RUNNING');
