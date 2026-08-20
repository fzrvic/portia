ALTER TABLE dbt_models
  ADD COLUMN test_definitions JSONB NOT NULL DEFAULT '[]'::jsonb;
