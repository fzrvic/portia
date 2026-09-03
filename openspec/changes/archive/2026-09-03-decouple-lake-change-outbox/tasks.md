## 1. Port & Infrastructure

- [x] 1.1 Add `record_event(&self, event: &LakeChangeEvent) -> Result<(), String>` to `LakeChangeOutboxRepository` in `apps/api/src/application/ports/lake_change_outbox.rs`.
- [x] 1.2 Implement `record_event` in `PostgresLakeChangeOutboxRepository` in `apps/api/src/infrastructure/postgres/lake_change_outbox.rs`.
- [x] 1.3 Remove outbox calls from `PostgresDatasetRepository` in `apps/api/src/infrastructure/postgres/dataset.rs`.
- [x] 1.4 Remove outbox calls from `PostgresLakeRepository` in `apps/api/src/infrastructure/postgres/lake.rs`.

## 2. Application Services

- [x] 2.1 Update `DatasetReconciliationService` in `apps/api/src/application/dataset_reconciliation.rs` to record outbox events on dataset mutations.
- [x] 2.2 Update `LakeApplicationService` and `LakeIngestionService` in `apps/api/src/application/lake.rs` and `lake_ingestion.rs` to record outbox events on lake table mutations.
- [x] 2.3 Update `SaveQueryResultToLake` in `apps/api/src/application/save_query_result.rs` to record outbox events on table creation.
- [x] 2.4 Update `DbtMaterializationService` in `apps/api/src/application/dbt_materialization.rs` to record outbox events on model promotion.
- [x] 2.5 Update dependency injection across `lib.rs`, `main.rs`, `worker.rs`, and test fakes.

## 3. Verification

- [x] 3.1 Verify architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
