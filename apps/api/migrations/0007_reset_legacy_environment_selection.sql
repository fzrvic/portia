-- The v2 repository starts with no active warehouse. Old environment files are
-- intentionally detached by this reset and cannot be queried through v2.
UPDATE data_environments SET config = '{}'::jsonb;
