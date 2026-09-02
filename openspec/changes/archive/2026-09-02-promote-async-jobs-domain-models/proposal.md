## Why

Currently, background asynchronous jobs and progress models across Dataset reconciliation, Lake ingestion, Kaggle raw imports, and Google Drive raw imports are defined as anemic DTO records scattered across multiple application port files (`application/ports/dataset.rs`, `ports/lake.rs`, `ports/raw_job.rs`, `ports/google_drive_job.rs`, `ports/raw.rs`).

Promoting these models into a unified domain hierarchy (`apps/api/src/domain/jobs/` and `apps/api/src/domain/raw_assets/`):
1. Establishes strongly-typed domain entities for `DatasetReconciliationJob`, `LakeImportJob`, `KaggleImportJob`, and `GoogleDriveImportJob` with typed status state machines and progress trackers.
2. Promotes `KaggleRemoteFile` and `KaggleSearchResult` to `domain/raw_assets/` value objects.
3. Eliminates all remaining `*JobRecord` and `*FileRecord` DTOs from application repository traits (`DatasetJobRepository`, `LakeJobRepository`, `RawJobRepository`, `GoogleDriveJobRepository`).

## What Changes

- **Create `apps/api/src/domain/jobs/` Hierarchy**:
  - `progress.rs`: `ImportProgress` value object tracking transferred bytes, max bytes, and percentage completion.
  - `reconciliation.rs`: `DatasetReconciliationJob` entity with typed `DatasetOperation` and `JobStatus`.
  - `lake.rs`: `LakeImportJob` entity tracking raw files and generated lake table IDs.
  - `kaggle.rs`: `KaggleImportJob` entity tracking dataset references, download metrics, and metadata.
  - `google_drive.rs`: `GoogleDriveImportJob` entity tracking file IDs and download metrics.
  - `mod.rs`: Export all job models and update `domain/mod.rs`.
- **Relocate Raw External Catalog Models**:
  - `apps/api/src/domain/raw_assets/kaggle.rs`: `KaggleRemoteFile` and `KaggleSearchResult` value objects.
- **Direct Domain Ports**:
  - Update `DatasetJobRepository`, `LakeJobRepository`, `RawJobRepository`, and `GoogleDriveJobRepository` to operate directly on domain job models.
- **Infrastructure & Adapters**:
  - Update PostgreSQL row mappers in `infrastructure/postgres/` for all job tables.
  - Update workflow activities and application services to orchestrate with domain job entities.

## Capabilities

### New Capabilities
<!-- Pure internal domain refactoring; no new capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/domain/jobs/`, `apps/api/src/domain/raw_assets/`, `apps/api/src/application/ports/`, `apps/api/src/infrastructure/postgres/`.
- **APIs & MCP**: No changes to HTTP endpoints or MCP tools.
- **Database**: No database migrations required.
