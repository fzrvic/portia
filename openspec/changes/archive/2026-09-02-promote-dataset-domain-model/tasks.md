## 1. Dataset Domain Models

- [x] 1.1 Create `apps/api/src/domain/datasets/name.rs` with `DatasetName` value object, length validation, trimming, and `Display`/`FromStr` traits; verify with unit tests.
- [x] 1.2 Create `apps/api/src/domain/datasets/operation.rs` with `DatasetOperation` enum, string conversion, and validation; verify with unit tests.
- [x] 1.3 Create `apps/api/src/domain/datasets/dataset.rs` with `Dataset` aggregate root, table membership attachment/detachment, and invariant methods; verify with unit tests.
- [x] 1.4 Export dataset domain models in `apps/api/src/domain/datasets/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::datasets::`.

## 2. Ports and Application Integration

- [x] 2.1 Update `apps/api/src/application/ports/dataset.rs` to consume `Dataset` and `DatasetOperation` in `DatasetRepository` and `DatasetJobRepository`.
- [x] 2.2 Update `apps/api/src/application/dataset.rs` and `apps/api/src/application/dataset_reconciliation.rs` to orchestrate with the rich `Dataset` aggregate.
- [x] 2.3 Update `apps/api/src/infrastructure/postgres/dataset.rs` and `dataset_job.rs` to map to/from domain `Dataset` entities.

## 3. Architecture and Contract Verification

- [x] 3.1 Verify zero forbidden framework/persistence imports in `domain/datasets/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets` and `python3 apps/api/tests/verify_task_projection_contract.py`.
