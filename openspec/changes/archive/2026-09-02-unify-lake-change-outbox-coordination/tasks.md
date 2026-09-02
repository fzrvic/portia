## 1. Domain Lake Change Event Models

- [x] 1.1 Create `apps/api/src/domain/lake/change_event.rs` defining `LakeChangeType` and `LakeChangeEvent` with unit tests for parsing and serialization.
- [x] 1.2 Re-export `LakeChangeType` and `LakeChangeEvent` in `apps/api/src/domain/lake/mod.rs` and `apps/api/src/domain/lake.rs`.

## 2. Infrastructure Outbox Coordination Adapter

- [x] 2.1 Implement `PostgresLakeChangeOutboxRepository::record_event_conn` in `apps/api/src/infrastructure/postgres/lake_change_outbox.rs` and add unit tests.
- [x] 2.2 Refactor `PostgresDatasetRepository` in `apps/api/src/infrastructure/postgres/dataset.rs` to use `record_event_conn` for create, update, and delete outbox events.
- [x] 2.3 Refactor `PostgresLakeRepository` in `apps/api/src/infrastructure/postgres/lake.rs` to use `record_event_conn` for query export, raw file, delete, and dbt materialization outbox events.

## 3. Verification

- [x] 3.1 Verify architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
