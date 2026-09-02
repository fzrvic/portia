## Why

Currently, the Raw domain module (`apps/api/src/domain/raw_assets.rs`) defines value objects such as `RawAssetName`, `RawAssetFormat`, and `RawSourceMetadata`, but the full entity representations of ingested raw assets and their constituent tabular files are defined as flat persistence records (`RawAssetRecord`, `RawFileRecord`) in `apps/api/src/application/ports/raw.rs`. Additionally, external provider representations (`Kaggle`, `GoogleDrive`) and job statuses are fragmented across multiple separate port files.

Promoting `RawAsset` into a domain aggregate root alongside `RawFile` entities and a typed `ImportProvider` enum consolidates file format validation, archive explosion models, size limits, and provider provenance within the domain layer.

## What Changes

- **Create `apps/api/src/domain/raw_assets/` Module Hierarchy**:
  - `name.rs`: `RawAssetName` identifier with directory traversal rejection.
  - `format.rs`: `RawAssetFormat` enum (`CSV`, `JSONL`, `PARQUET`, `SQLITE`, `ZIP`) and MIME-type detection.
  - `provider.rs`: `ImportProvider` enum (`DirectUpload`, `Kaggle`, `GoogleDrive`) encapsulating provider-specific metadata.
  - `file.rs`: `RawFile` entity representing individual tabular files within an asset.
  - `asset.rs`: `RawAsset` aggregate root combining asset metadata, format, provider provenance, and child `RawFile`s.
  - `mod.rs`: Re-export all domain raw asset models.
- **Refactor Application & Ports**:
  - Update `RawRepository` in `apps/api/src/application/ports/raw.rs` and application services (`raw_asset.rs`, `raw_import/`) to consume `RawAsset` and `RawFile` domain models.
  - Update `PostgresRawRepository` to map between PostgreSQL tables (`raw_assets`, `raw_files`) and the `RawAsset` aggregate.
- **Verification**:
  - Unit tests verifying raw asset construction, archive containment, format parsing, and size validation.
  - Run architecture boundary tests (`python3 apps/api/tests/verify_architecture_boundaries.py`).

## Capabilities

### New Capabilities
<!-- Internal domain model enhancement; no new external capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/domain/raw_assets/`, `apps/api/src/application/ports/raw.rs`, `apps/api/src/application/raw_asset.rs`, `apps/api/src/infrastructure/postgres/raw.rs`.
- **APIs & MCP**: No changes to HTTP API paths, multipart upload behavior, OpenAPI contracts, or MCP tools.
- **Database**: No migrations required; existing PostgreSQL tables (`raw_assets`, `raw_files`, `dataset_import_jobs`, `google_drive_import_jobs`) remain unchanged.
