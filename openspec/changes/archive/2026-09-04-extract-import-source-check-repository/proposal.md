## Why

Kaggle and Google Drive import submission both issue the same PostgreSQL query directly from external-import managers to detect an already imported Raw source. This duplicates persistence logic outside the Raw ingestion repository boundary and makes that check harder to isolate and test.

## What Changes

- Move the workspace-scoped Raw source-key existence query from the Kaggle and Google Drive import managers into the PostgreSQL Raw repository.
- Have both import managers delegate duplicate-source detection to that repository while preserving their provider-specific duplicate messages and current submission behavior.
- Add focused unit coverage for the repository-facing behavior and both manager paths that consume it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. This is a persistence-boundary refactor with no observable requirement change.

## Impact

- Affected bounded context: Raw ingestion, specifically duplicate detection for externally sourced Raw assets.
- Affected code: `apps/api/src/infrastructure/imports/{kaggle,google_drive}.rs`, the Raw repository port as needed for testable delegation, and `apps/api/src/infrastructure/postgres/raw.rs`.
- HTTP, OpenAPI, MCP, Temporal workflow identifiers, browser UI, persisted data layout, storage layout, and migrations are unaffected.
- The existing PostgreSQL query and duplicate semantics remain compatible; no data migration, rollout action, destructive operation, or compensation change is required.
- No new external dependency or provider API behavior is introduced.
