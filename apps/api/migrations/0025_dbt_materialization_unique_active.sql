WITH ranked AS (
  SELECT id,
         row_number() OVER (PARTITION BY model_id ORDER BY created_at DESC, id DESC) AS position
  FROM dbt_materialization_runs
  WHERE status IN ('QUEUED', 'RUNNING')
)
UPDATE dbt_materialization_runs
SET status = 'FAILED',
    error_message = 'Superseded by a newer active materialization during migration',
    completed_at = NOW()
WHERE id IN (SELECT id FROM ranked WHERE position > 1);

CREATE UNIQUE INDEX idx_dbt_materialization_runs_one_active_model
  ON dbt_materialization_runs(model_id)
  WHERE status IN ('QUEUED', 'RUNNING');
