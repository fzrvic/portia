## Why

Six job repository adapters in `apps/api/src/infrastructure/postgres/` (`dataset_job.rs`, `dbt_materialization.rs`, `google_drive_job.rs`, `lake_job.rs`, `raw_job.rs`, and `workspace_lake_refresh.rs`) violate Domain-Driven Design and single-responsibility principles by directly coupling to the `workflow_dispatch_outbox` table.

Specifically, inside their entity creation methods, these persistence repositories:
1. Construct domain task commands (`DatasetReconciliationCommand`, `DbtMaterializationCommand`, `LakeIngestionCommand`, `WorkspaceLakeRefreshCommand`, etc.).
2. Construct `WorkflowDispatchEnvelope` records.
3. Directly invoke `PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &dispatch_envelope)` to write outbox rows across table boundaries.

This creates tight coupling between job CRUD adapters and the outbox subsystem, violates repository encapsulation, duplicates command/envelope mapping logic across persistence adapters, and prevents repositories from being tested or swapped as simple, isolated CRUD adapters.

## What Changes

- **Repository Adapter Purification**:
  - Remove all outbox references, envelope creation, domain task command construction, and `enqueue_conn` calls from:
    - `PostgresDatasetJobRepository::create_reconciliation_job`
    - `PostgresDbtMaterializationRepository::create`
    - `PostgresLakeJobRepository::create_lake_import_job`
    - `PostgresWorkspaceLakeRefreshRepository::create_or_find_active`
    - `PostgresGoogleDriveJobRepository::create_google_drive_import_job`
    - `PostgresRawJobRepository::create_kaggle_import_job`
  - Each job repository becomes a pure CRUD adapter responsible solely for persisting its own entity table.
  - Make `enqueue_conn` private to `PostgresWorkflowDispatchOutboxRepository`.

- **Application Layer Orchestration**:
  - Delegate `WorkflowDispatchEnvelope` construction and outbox recording to the application service / manager layer via the existing `WorkflowDispatchOutboxRepository::enqueue` port trait:
    - `DatasetApplicationService`: enqueues reconciliation dispatch envelope upon preparing reconciliation jobs.
    - `LakeApplicationService`: enqueues lake import dispatch envelope upon preparing lake imports.
    - `LakeChangeDispatcher`: enqueues workspace lake refresh dispatch envelope upon creating a new active refresh job.
    - `DbtProjectApplicationService`: provides a unified `start_materialization` use case that coordinates model validation, run creation, and dispatch envelope enqueuing, used by HTTP and MCP routes.
    - `GoogleDriveImportManager` & `KaggleImportManager`: enqueue import dispatch envelopes upon job submission.

- **Dependency Injection & Wiring**:
  - Wire `workflow_dispatch_outbox_repo` into the application services and managers in `apps/api/src/main.rs`, `apps/api/src/bin/worker.rs`, and test fakes.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None. (This is an internal architectural refactoring conforming to DDD layer separation and repository purification; `skip_specs: true` is set.)

## Impact

- **Affected Code**:
  - `apps/api/src/infrastructure/postgres/{dataset_job, dbt_materialization, google_drive_job, lake_job, raw_job, task_dispatch, workspace_lake_refresh}.rs`
  - `apps/api/src/application/{dataset, lake, lake_change_dispatcher, dbt}.rs`
  - `apps/api/src/infrastructure/imports/{google_drive, kaggle}.rs`
  - `apps/api/src/routes/dbt.rs` and `apps/api/src/mcp/tools/dbt.rs`
  - `apps/api/src/{lib, main}.rs` and `apps/api/src/bin/worker.rs`
- **APIs & MCP**: No changes to HTTP endpoints, OpenAPI contracts, or MCP tool schemas/semantics.
- **Database & Migrations**: No database schema changes, table alterations, or migrations needed.
- **Temporal & Durable Tasks**: Preserves all workflow IDs, queues (`learnsql-jobs`), task kinds, and dispatch behavior.
