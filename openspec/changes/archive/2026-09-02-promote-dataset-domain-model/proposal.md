## Why

Currently, the `domain/datasets.rs` module contains only a single helper function (`validate_name`), while the core concept of a Dataset is treated as an anemic data transfer object (`DatasetRecord`) in `apps/api/src/application/ports/dataset.rs`, and reconciliation operations are passed around as raw string literals (`"CREATE"`, `"UPDATE"`, `"DELETE"`).

Promoting `Dataset` into a rich domain aggregate in `apps/api/src/domain/datasets/` guarantees membership invariants (unique table IDs, validated dataset names), defines strongly typed operations, and encapsulates table delta calculations needed during environment schema reconciliation.

## What Changes

- **Create `apps/api/src/domain/datasets/` Module**:
  - `name.rs`: `DatasetName` value object with strict trimming and length validation.
  - `dataset.rs`: `Dataset` aggregate root with methods for table attachment, detachment, renaming, and membership inspection.
  - `operation.rs`: `DatasetOperation` enum (`Create`, `Update`, `Delete`) with typed parameters.
  - `mod.rs`: Re-export all dataset domain models and maintain compatibility with existing callers.
- **Refactor Application & Port Layers**:
  - Update `DatasetRepository` trait and application services (`apps/api/src/application/dataset.rs`, `apps/api/src/application/dataset_reconciliation.rs`) to use the rich `Dataset` domain model and `DatasetOperation`.
- **Unit & Architecture Testing**:
  - Add comprehensive unit tests in `domain/datasets/` covering aggregate invariant enforcement and operations.
  - Verify strict architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.

## Capabilities

### New Capabilities
<!-- Internal domain model enhancement; no new external capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/domain/datasets/`, `apps/api/src/application/ports/dataset.rs`, `apps/api/src/application/dataset.rs`, `apps/api/src/infrastructure/postgres/dataset.rs`.
- **APIs & MCP**: No changes to HTTP API paths, OpenAPI schemas, status codes, or MCP tools.
- **Database**: No schema migrations required; existing PostgreSQL tables (`datasets`, `dataset_lake_tables`) remain unchanged.
