## 1. Domain Dispatch Factory

- [x] 1.1 Add `WorkflowDispatchEnvelope::from_command` factory method and unit tests in `apps/api/src/application/ports/task_dispatch.rs`.

## 2. Repository Outbox Adapter Refactoring

- [x] 2.1 Refactor `PostgresDatasetJobRepository` in `apps/api/src/infrastructure/postgres/dataset_job.rs` to use `DatasetReconciliationCommand` and `from_command`.
- [x] 2.2 Refactor `PostgresDbtMaterializationRepository` in `apps/api/src/infrastructure/postgres/dbt_materialization.rs` to use `DbtMaterializationCommand` and `from_command`.
- [x] 2.3 Refactor `PostgresGoogleDriveJobRepository` in `apps/api/src/infrastructure/postgres/google_drive_job.rs` to use `GoogleDriveRawImportCommand` and `from_command`.
- [x] 2.4 Refactor `PostgresLakeJobRepository` in `apps/api/src/infrastructure/postgres/lake_job.rs` to use `LakeIngestionCommand` and `from_command`.
- [x] 2.5 Refactor `PostgresRawJobRepository` in `apps/api/src/infrastructure/postgres/raw_job.rs` to use `KaggleRawImportCommand` and `from_command`.
- [x] 2.6 Refactor `PostgresWorkspaceLakeRefreshRepository` in `apps/api/src/infrastructure/postgres/workspace_lake_refresh.rs` to use `WorkspaceLakeRefreshCommand` and `from_command`.

## 3. Verification

- [x] 3.1 Verify architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
