## Context

See proposal.md - Why.

## Goals / Non-Goals

**Goals:**
- Make `PostgresDatasetRepository` pure CRUD for datasets and dataset tables.
- Make `PostgresLakeRepository` pure CRUD for lake tables and lake table origins.
- Add `record_event` to the `LakeChangeOutboxRepository` port trait.
- Coordinate event emission in application services when datasets or lake tables change.

**Non-Goals:**
- Modifying the underlying database schema or `lake_change_outbox` table layout.
- Refactoring `workflow_dispatch_outbox` (deferred to Phase 2).

## Decisions

### Decision 1: Expose `record_event` on `LakeChangeOutboxRepository` Port
Update `apps/api/src/application/ports/lake_change_outbox.rs`:
```rust
#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeChangeOutboxRepository: Send + Sync {
    async fn record_event(&self, event: &LakeChangeEvent) -> Result<(), String>;
    async fn pending_workspaces(&self, limit: i64) -> Result<Vec<Uuid>, String>;
    async fn claim_workspace(&self, workspace_id: Uuid) -> Result<Vec<LakeChangeOutboxEvent>, String>;
    async fn release(&self, event_ids: &[Uuid]) -> Result<(), String>;
    async fn acknowledge(&self, event_ids: &[Uuid]) -> Result<(), String>;
    async fn max_revision(&self, event_ids: &[Uuid]) -> Result<i64, String>;
}
```

### Decision 2: Purify Repository Adapters
- In `PostgresDatasetRepository`: remove calls to `PostgresLakeChangeOutboxRepository::record_event_conn` from `create`, `update`, and `delete`.
- In `PostgresLakeRepository`: remove calls to `PostgresLakeChangeOutboxRepository::record_event_conn` from `create_lake_table`, `register_raw_file_table`, `delete_lake_table`, and `promote_dbt_model_to_lake_table`.

### Decision 3: Application Services Record Outbox Events
Inject `Arc<dyn LakeChangeOutboxRepository>` (optional where appropriate) into:
- `DatasetReconciliationService`: emits `LakeChangeType::DatasetMembershipChanged` after creating, updating, or deleting datasets.
- `SaveQueryResultToLake`: emits `LakeChangeType::Created` after `create_lake_table`.
- `LakeApplicationService` / `LakeIngestionService`: emits `LakeChangeType::Created` / `Replaced` / `Deleted`.
- `DbtMaterializationService`: emits `LakeChangeType::Materialized` after promoting models to lake tables.

## Risks / Trade-offs

- [Risk] If an application service crashes after saving an entity mutation but before writing to `lake_change_outbox`, the change would not be buffered in the outbox.
  → *Mitigation*: For dataset reconciliations, dbt materializations, and lake imports running inside durable workflows or transactions, the workflow retries or handles reconciliation deterministically. Furthermore, `reconcile_legacy_environments` on startup provisions and checks existing state.

## Migration Plan

1. Update `LakeChangeOutboxRepository` port and Postgres implementation with `record_event`.
2. Remove outbox writes from `PostgresDatasetRepository` and `PostgresLakeRepository`.
3. Update application services (`dataset_reconciliation`, `lake`, `lake_ingestion`, `save_query_result`, `dbt_materialization`) to inject `LakeChangeOutboxRepository` and record change events.
4. Update wiring and tests.
