UPDATE data_environments
SET config = config - 'active_warehouse_id'
WHERE config ? 'active_warehouse_id';
