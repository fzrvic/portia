## Why

LearnSQL is already a substantial working system, but its authoritative behavior is distributed across Rust, TypeScript, SQL migrations, OpenAPI, MCP handlers, Temporal workflows, tests, and operational documentation. A reverse-engineered OpenSpec baseline is needed so future changes can be evaluated against explicit capabilities and compatibility requirements instead of rediscovering intent from implementation.

## What Changes

- Document the existing workspace, data repository, environment, query, dbt, workflow, HTTP/MCP, and browser-workbench behavior as testable requirements.
- Record current architectural boundaries, data ownership, asynchronous orchestration, compensation, and compatibility constraints.
- Establish evidence-based validation tasks that compare the specifications with source code and existing automated contracts.
- Make no runtime, API, persistence, workflow-identifier, or user-interface behavior changes.

## Capabilities

### New Capabilities

- `workspace-management`: Default-user workspace creation, discovery, selection, deletion, and scoped cleanup.
- `raw-data-ingestion`: Immutable local-upload, Kaggle, and Google Drive ingestion into the Raw repository.
- `lake-catalog`: Typed Raw-to-Lake imports, query-result persistence, lineage, schema metadata, and Lake-table lifecycle.
- `dataset-reconciliation`: Dataset membership management and reconciliation into DuckDB and SQLite environments.
- `data-environments`: Environment provisioning, provider-neutral schema inspection, defaults, and stable database locations.
- `query-execution`: Durable read-only SQL submission, cancellation, bounded results, history, and status delivery.
- `dbt-transformation`: Versioned dbt projects and models, controlled builds, Lake promotion, provenance, cancellation, and retention.
- `durable-workflows`: Temporal queues, deterministic workflow identity, retries, heartbeats, recovery, and application-service activity boundaries.
- `protocol-interfaces`: HTTP/OpenAPI and MCP exposure, parity rules, authentication, task behavior, and destructive-operation safeguards.
- `interactive-sql-workbench`: Browser workspace/environment selection, editor, schema browsing, results, history, and repository workflows.

### Modified Capabilities

None. The main specification set is empty, and this change documents existing behavior without changing requirements.

## Impact

- Adds planning artifacts under `openspec/changes/document-existing-learnsql-platform/` only.
- Uses the current implementation in `apps/api`, `apps/web`, migrations, `docs/openapi.yaml`, Compose configuration, tests, and operational documentation as evidence.
- Introduces no dependency, database migration, public contract, Temporal identifier, storage layout, or deployed-system change.
- After review, archiving this documentation-only change will establish the first main OpenSpec capability baseline.
