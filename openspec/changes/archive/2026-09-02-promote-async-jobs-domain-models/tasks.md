## 1. Domain Job and External Catalog Models

- [x] 1.1 Create `apps/api/src/domain/jobs/progress.rs` and `reconciliation.rs` defining `ImportProgress` and `DatasetReconciliationJob`; verify with unit tests.
- [x] 1.2 Create `apps/api/src/domain/jobs/lake.rs`, `kaggle.rs`, and `google_drive.rs` defining `LakeImportJob`, `KaggleImportJob`, and `GoogleDriveImportJob`; verify with unit tests.
- [x] 1.3 Create `apps/api/src/domain/raw_assets/kaggle.rs` defining `KaggleRemoteFile` and `KaggleSearchResult`; verify with unit tests.
- [x] 1.4 Export all models in `apps/api/src/domain/jobs/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::jobs::`.

## 2. Direct Domain Ports and Application Migration

- [x] 2.1 Update `apps/api/src/application/ports/dataset.rs`, `ports/lake.rs`, `ports/raw_job.rs`, and `ports/google_drive_job.rs` to use domain job models directly, eliminating `*Record` structs while providing type aliases.
- [x] 2.2 Update PostgreSQL row mappers in `apps/api/src/infrastructure/postgres/` for dataset, lake, kaggle, and google drive jobs.
- [x] 2.3 Update application services and Temporal workflow activities to orchestrate with domain job models.

## 3. Architecture and Verification

- [x] 3.1 Verify zero forbidden framework/persistence imports in `domain/jobs/` and `domain/raw_assets/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
