CREATE TABLE warehouse_datasets (
  id UUID PRIMARY KEY,
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name VARCHAR(255) NOT NULL,
  description TEXT,
  table_ids JSONB NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE (workspace_id, name)
);

CREATE TABLE warehouse_loads (
  id UUID PRIMARY KEY,
  warehouse_dataset_id UUID NOT NULL REFERENCES warehouse_datasets(id) ON DELETE CASCADE,
  environment_id UUID NOT NULL REFERENCES data_environments(id) ON DELETE CASCADE,
  provider_type VARCHAR(20) NOT NULL,
  file_path TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO warehouse_datasets (id, workspace_id, name, table_ids, created_at)
  SELECT id, workspace_id, name, table_ids, created_at FROM warehouse_snapshots;
INSERT INTO warehouse_loads (id, warehouse_dataset_id, environment_id, provider_type, file_path, created_at)
  SELECT id, id, environment_id, provider_type, file_path, created_at FROM warehouse_snapshots;

UPDATE data_environments
SET config = config
  || jsonb_build_object('active_warehouse_dataset_id', config->'active_warehouse_id')
  || jsonb_build_object('active_warehouse_load_id', config->'active_warehouse_id')
WHERE config ? 'active_warehouse_id';

DROP TABLE warehouse_snapshots;
CREATE INDEX idx_warehouse_datasets_workspace ON warehouse_datasets(workspace_id, created_at DESC);
CREATE INDEX idx_warehouse_loads_environment ON warehouse_loads(environment_id, created_at DESC);
