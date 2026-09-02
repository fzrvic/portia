## Why

In `apps/api/src/application/ports/query_execution.rs`, SQL query executions are represented as `QueryExecutionRecord` and `QueryExecutionTaskRecord`. While `apps/api/src/domain/query_execution.rs` defines `ExecutionStatus` and `QueryPurpose`, the aggregate entity itself is missing from the domain. As a result, execution lifecycle transitions (e.g. `start`, `complete`, `fail`, `request_cancellation`) and result truncation guards are spread across application services and database row mapping.

Promoting `QueryExecution` to a dedicated rich aggregate root in `apps/api/src/domain/query_execution/` encapsulates execution status state machines, execution durations, row count capping, and cancellation request handling in domain logic.

## What Changes

- **Create `apps/api/src/domain/query_execution/` Module**:
  - `aggregate.rs`: `QueryExecution` aggregate root with guarded lifecycle methods (`start`, `complete`, `fail`, `request_cancellation`) and constructor SQL validation.
  - `task.rs`: `QueryExecutionTask` value object.
  - `status.rs`: `ExecutionStatus` state machine with transition guards.
  - `purpose.rs`: `QueryPurpose` (`Editor`, `Preview`) with default result limits.
  - `mod.rs`: Re-export all query execution domain types.
- **Direct Domain Port in `application/ports/query_execution.rs`**:
  - Update `QueryExecutionRepository` trait to accept and return `QueryExecution` and `QueryExecutionTask` directly, eliminating `QueryExecutionRecord` and `QueryExecutionTaskRecord`.
- **Infrastructure & Adapters**:
  - Update `infrastructure/postgres/query_execution.rs` to map PostgreSQL rows directly to/from `QueryExecution`.
  - Update `application/query_execution.rs` and `application/query_execution_runner.rs` to orchestrate directly with domain models.

## Capabilities

### New Capabilities
<!-- Pure internal domain refactoring; no new capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/domain/query_execution/`, `apps/api/src/application/ports/query_execution.rs`, `apps/api/src/infrastructure/postgres/query_execution.rs`, `apps/api/src/application/query_execution.rs`.
- **APIs & MCP**: No changes to HTTP endpoints, OpenAPI schemas, or MCP tools.
- **Database**: No database migrations required.
