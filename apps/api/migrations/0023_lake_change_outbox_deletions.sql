ALTER TABLE lake_change_outbox
  DROP CONSTRAINT lake_change_outbox_lake_table_id_fkey;
ALTER TABLE lake_change_outbox
  ALTER COLUMN lake_table_id DROP NOT NULL;
ALTER TABLE lake_change_outbox
  ADD CONSTRAINT lake_change_outbox_lake_table_id_fkey
  FOREIGN KEY (lake_table_id) REFERENCES lake_tables(id) ON DELETE SET NULL;
