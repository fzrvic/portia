ALTER TABLE dbt_models
  ADD COLUMN revision_id UUID REFERENCES dbt_project_revisions(id) ON DELETE RESTRICT;

CREATE INDEX idx_dbt_models_revision ON dbt_models(revision_id);
