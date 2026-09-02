## 1. Lake Domain Models

- [x] 1.1 Create `apps/api/src/domain/lake/name.rs` with `LakeTableName` value object and normalization functions; verify with unit tests.
- [x] 1.2 Create `apps/api/src/domain/lake/origin.rs` defining `LakeProducer` enum with string conversion and parsing; verify with unit tests.
- [x] 1.3 Create `apps/api/src/domain/lake/status.rs` defining `LakeTableStatus` enum; verify with unit tests.
- [x] 1.4 Create `apps/api/src/domain/lake/table.rs` defining `LakeTable` aggregate root with deletion invariants; verify with unit tests.
- [x] 1.5 Export all models in `apps/api/src/domain/lake/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::lake::`.

## 2. Application and Ports Integration

- [x] 2.1 Update `apps/api/src/application/ports/lake.rs` repository traits to use `LakeTable` and `LakeProducer`.
- [x] 2.2 Update `apps/api/src/application/lake.rs`, `lake_ingestion.rs`, and `dbt_lake_promotion.rs` to orchestrate with `LakeTable` aggregates.
- [x] 2.3 Update `apps/api/src/infrastructure/postgres/lake.rs` mapping to/from `LakeTable` domain entities.

## 3. Architecture and Suite Verification

- [x] 3.1 Verify zero forbidden framework/persistence imports in `domain/lake/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets` and `python3 apps/api/tests/verify_task_projection_contract.py`.
