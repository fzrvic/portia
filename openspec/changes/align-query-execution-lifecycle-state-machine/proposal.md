## Why

Currently, query execution state transitions and cross-table lookups are embedded in PostgreSQL repository adapters:
1. `PostgresQueryExecutionRepository::cancel` executes status string matching (`QUEUED` vs `RUNNING`) in SQL `match` branches to determine whether to set `status = 'CANCELLED'` or `cancel_requested = true`.
2. `PostgresQueryExecutionRepository::submit` executes a cross-table query against `query_engines` to resolve default engine IDs instead of receiving it from the application layer.

This leaks domain state machine rules into the database adapter and prevents pure unit testing of query cancellation transitions.

## What Changes

- Add state transition method `request_cancellation(&mut self, now: DateTime<Utc>) -> CancellationOutcome` to the `QueryExecution` aggregate root in `domain/query_execution/`.
- Update `QueryExecutionRepository` and `PostgresQueryExecutionRepository::cancel` to apply the domain transition to the loaded aggregate root.
- Move default query engine lookup or parameter passing to `QueryExecutionApplicationService::submit_query`.
- Add unit tests for `QueryExecution::request_cancellation` and application service cancellation orchestration.

## Capabilities

### New Capabilities
<!-- None: Pure architectural refactor -->

### Modified Capabilities
<!-- None: Pure architectural refactor -->

## Impact

- **Affected Modules**:
  - `apps/api/src/domain/query_execution/`
  - `apps/api/src/application/ports/query_execution.rs`
  - `apps/api/src/infrastructure/postgres/query_execution.rs`
  - `apps/api/src/application/query_execution.rs`
- **External Contracts**:
  - HTTP routes (`POST /api/workspaces/{id}/query/executions/{job_id}/cancel`), MCP query cancellation tool, and WebSocket/listen notification semantics remain 100% backward-compatible.
- **Database**: Zero schema changes or migrations.
