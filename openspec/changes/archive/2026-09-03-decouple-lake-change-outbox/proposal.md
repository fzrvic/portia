## Why

In `PostgresDatasetRepository` and `PostgresLakeRepository`, table operations currently call `PostgresLakeChangeOutboxRepository::record_event_conn` directly inside their SQL transactions. This mixes cross-context event recording into persistence adapters that should strictly focus on aggregate/entity CRUD for datasets and lake tables.
Furthermore, the `LakeChangeOutboxRepository` port trait does not expose a method to record events; event recording was only available via a static concrete method coupled to `sqlx::PgConnection`.

Decoupling the Lake Change Outbox from repository adapters ensures that:
- `PostgresDatasetRepository` and `PostgresLakeRepository` become pure CRUD persistence adapters.
- Outbox event recording is explicitly exposed via `LakeChangeOutboxRepository::record_event` on the port trait.
- Application services (`DatasetReconciliationService`, `LakeApplicationService`, `LakeIngestionService`, `SaveQueryResultToLake`, `DbtMaterializationService`) explicitly orchestrate event recording after state mutations.

## What Changes

- Add `async fn record_event(&self, event: &LakeChangeEvent) -> Result<(), String>` to `LakeChangeOutboxRepository` in `apps/api/src/application/ports/lake_change_outbox.rs`.
- Implement `record_event` in `PostgresLakeChangeOutboxRepository` in `apps/api/src/infrastructure/postgres/lake_change_outbox.rs`.
- Purify `PostgresDatasetRepository`: remove calls to `PostgresLakeChangeOutboxRepository::record_event_conn` in `create`, `update`, and `delete`.
- Purify `PostgresLakeRepository`: remove calls to `PostgresLakeChangeOutboxRepository::record_event_conn` in `create_lake_table`, `register_raw_file_table`, `delete_lake_table`, and `promote_dbt_model_to_lake_table`.
- Update application services to inject `LakeChangeOutboxRepository` and record `LakeChangeEvent` upon completing lake and dataset mutations.
- Update service wiring in `lib.rs`, `main.rs`, `worker.rs`, and unit test fakes.

## Capabilities

### New Capabilities
<!-- None: Architectural refactoring -->

### Modified Capabilities
<!-- None: Architectural refactoring -->

## Impact

- **Affected Modules**:
  - `apps/api/src/application/ports/lake_change_outbox.rs`
  - `apps/api/src/infrastructure/postgres/lake_change_outbox.rs`
  - `apps/api/src/infrastructure/postgres/dataset.rs`
  - `apps/api/src/infrastructure/postgres/lake.rs`
  - `apps/api/src/application/dataset_reconciliation.rs`
  - `apps/api/src/application/lake.rs`
  - `apps/api/src/application/lake_ingestion.rs`
  - `apps/api/src/application/save_query_result.rs`
  - `apps/api/src/application/dbt_materialization.rs`
  - `apps/api/src/lib.rs`, `apps/api/src/main.rs`, `apps/api/src/bin/worker.rs`
- **External Contracts**:
  - No changes to public HTTP APIs, MCP tools, or database schemas.
