## Why

Currently, whenever an asynchronous durable task job is created, 6 different PostgreSQL repository adapters hand-craft untyped JSON payloads (`serde_json::json!({ ... })`) and duplicate identical 15-line `WorkflowDispatchEnvelope` struct initializations:
1. `PostgresDatasetJobRepository` (Dataset Reconciliation)
2. `PostgresDbtMaterializationRepository` (dbt Materialization)
3. `PostgresGoogleDriveJobRepository` (Google Drive Raw Import)
4. `PostgresLakeJobRepository` (Lake Ingestion)
5. `PostgresRawJobRepository` (Kaggle Raw Import)
6. `PostgresWorkspaceLakeRefreshRepository` (Workspace Lake Refresh)

This duplicates boilerplate, bypasses the strongly typed domain commands in `domain/tasks/commands.rs`, and makes schema changes error-prone across adapters.

## What Changes

- Add a typed domain factory method `WorkflowDispatchEnvelope::from_command` (or `WorkflowDispatchEnvelope::new`) that serializes validated domain commands into the dispatch envelope.
- Refactor all 6 PostgreSQL job repositories to construct the typed domain command and create the envelope using the unified factory method before enqueuing.
- Add unit tests verifying envelope construction and payload serialization for each domain command type.

## Capabilities

### New Capabilities
<!-- None: Pure architectural refactor -->

### Modified Capabilities
<!-- None: Pure architectural refactor -->

## Impact

- **Affected Modules**:
  - `apps/api/src/application/ports/task_dispatch.rs`
  - `apps/api/src/domain/tasks/`
  - `apps/api/src/infrastructure/postgres/dataset_job.rs`
  - `apps/api/src/infrastructure/postgres/dbt_materialization.rs`
  - `apps/api/src/infrastructure/postgres/google_drive_job.rs`
  - `apps/api/src/infrastructure/postgres/lake_job.rs`
  - `apps/api/src/infrastructure/postgres/raw_job.rs`
  - `apps/api/src/infrastructure/postgres/workspace_lake_refresh.rs`
- **External Contracts**: No changes to HTTP, MCP, or Temporal workflow payloads/contracts.
- **Database**: Zero schema changes or migrations.
