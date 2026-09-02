## Why

Currently, writes to `lake_change_outbox` are copy-pasted as raw SQL `INSERT INTO lake_change_outbox ...` queries scattered across multiple repository files:
- `PostgresDatasetRepository` (`create`, `update`, `delete`)
- `PostgresLakeRepository` (`create_lake_table_from_query_parquet`, `register_raw_file_table`, `delete_lake_table`, `register_dbt_materialization`)

This duplicates raw SQL table columns, magic strings (`'DATASET_MEMBERSHIP_CHANGED'`, `'CREATED'`, `'REPLACED'`, `'DELETED'`, `'MATERIALIZED'`), and bypasses typed domain event contracts.

## What Changes

- Introduce a strongly typed `LakeChangeEvent` model in the domain layer (`domain/lake/`) capturing change types (`Created`, `Replaced`, `Deleted`, `Materialized`, `DatasetMembershipChanged`) and producer metadata.
- Provide a standardized, reusable `record_event_conn` method on `PostgresLakeChangeOutboxRepository` accepting any database transaction connection executor (`&mut sqlx::PgConnection` / `&mut sqlx::Transaction<'_, sqlx::Postgres>`).
- Replace raw SQL outbox string inserts across `PostgresDatasetRepository` and `PostgresLakeRepository` with the unified typed outbox recorder.
- Add unit tests verifying serialization and outbox event recording.

## Capabilities

### New Capabilities
<!-- None: Pure architectural refactor -->

### Modified Capabilities
<!-- None: Pure architectural refactor -->

## Impact

- **Affected Modules**:
  - `apps/api/src/domain/lake/`
  - `apps/api/src/application/ports/lake_change_outbox.rs`
  - `apps/api/src/infrastructure/postgres/lake_change_outbox.rs`
  - `apps/api/src/infrastructure/postgres/dataset.rs`
  - `apps/api/src/infrastructure/postgres/lake.rs`
- **External Contracts**: No changes to HTTP, MCP, or Temporal interfaces.
- **Database**: Zero schema changes or migrations.
