## 1. Repository Adapter Purification

- [x] 1.1 Remove outbox calls and envelope creation from `PostgresDatasetJobRepository::create_reconciliation_job` in `apps/api/src/infrastructure/postgres/dataset_job.rs`.
- [x] 1.2 Remove outbox calls and envelope creation from `PostgresLakeJobRepository::create_lake_import_job` in `apps/api/src/infrastructure/postgres/lake_job.rs`.
- [x] 1.3 Remove outbox calls and envelope creation from `PostgresWorkspaceLakeRefreshRepository::create_or_find_active` in `apps/api/src/infrastructure/postgres/workspace_lake_refresh.rs`.
- [x] 1.4 Remove outbox calls and envelope creation from `PostgresDbtMaterializationRepository::create` in `apps/api/src/infrastructure/postgres/dbt_materialization.rs`.
- [x] 1.5 Remove outbox calls and envelope creation from `PostgresGoogleDriveJobRepository::create_google_drive_import_job` in `apps/api/src/infrastructure/postgres/google_drive_job.rs` and `PostgresRawJobRepository::create_kaggle_import_job` in `apps/api/src/infrastructure/postgres/raw_job.rs`.
- [x] 1.6 Encapsulate `PostgresWorkflowDispatchOutboxRepository::enqueue_conn` as a private internal method in `apps/api/src/infrastructure/postgres/task_dispatch.rs`.

## 2. Application Layer Orchestration

- [x] 2.1 Update `DatasetApplicationService` in `apps/api/src/application/dataset.rs` to enqueue reconciliation dispatch envelopes into `WorkflowDispatchOutboxRepository`.
- [x] 2.2 Update `LakeApplicationService` in `apps/api/src/application/lake.rs` to enqueue lake import dispatch envelopes into `WorkflowDispatchOutboxRepository`.
- [x] 2.3 Update `LakeChangeDispatcher` in `apps/api/src/application/lake_change_dispatcher.rs` to enqueue workspace lake refresh dispatch envelopes into `WorkflowDispatchOutboxRepository`.
- [x] 2.4 Add `start_materialization` to `DbtProjectApplicationService` in `apps/api/src/application/dbt.rs` to coordinate model lookup, run creation, and outbox enqueuing, and update `routes/dbt.rs` and `mcp/tools/dbt.rs`.
- [x] 2.5 Update `GoogleDriveImportManager` in `apps/api/src/infrastructure/imports/google_drive.rs` and `KaggleImportManager` in `apps/api/src/infrastructure/imports/kaggle.rs` to enqueue dispatch envelopes into `WorkflowDispatchOutboxRepository`.
- [x] 2.6 Update dependency injection in `apps/api/src/main.rs`, `apps/api/src/bin/worker.rs`, and test fakes.

## 3. Verification

- [x] 3.1 Verify architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite with `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
