## Context

See proposal.md - Why.

## Goals / Non-Goals

**Goals:**
- Provide `CancellationOutcome` enum in `domain/query_execution/`:
  ```rust
  pub enum CancellationOutcome {
      CancelledImmediate,
      CancelRequested,
      AlreadyTerminal,
  }
  ```
- Implement `QueryExecution::request_cancellation(&mut self, now: DateTime<Utc>) -> CancellationOutcome` ensuring that:
  - If `QUEUED`: `status = "CANCELLED"`, `cancel_requested = true`, `error_message = Some("Query cancelled before execution")`, `completed_at = Some(now)`.
  - If `RUNNING`: `cancel_requested = true`.
  - If terminal: returns `AlreadyTerminal`.
- Make `PostgresQueryExecutionRepository::cancel` load the `QueryExecution` aggregate, call `request_cancellation()`, and save the resulting aggregate back to the database.
- Allow `QueryExecutionRepository::submit` to accept optional `query_engine_id: Option<Uuid>`.

**Non-Goals:**
- Removing the PostgreSQL `pg_notify` query event mechanism for workers.
- Altering `query_executions` database column types.

## Decisions

### Decision 1: Aggregate Root Drives Cancellation Transitions
- Rather than executing conditional SQL update statements based on string matching in PostgreSQL, the aggregate root `QueryExecution` encapsulates all cancellation transition rules and invariants.

### Decision 2: Transactional Save on State Change
- `PostgresQueryExecutionRepository::cancel` fetches the row `FOR UPDATE`, converts to `QueryExecution` domain aggregate, calls `request_cancellation(now)`, and only executes the `UPDATE query_executions` if the outcome is not `AlreadyTerminal`.

## Risks / Trade-offs

- [Risk] Database row locking vs concurrent execution worker completion.
  → *Mitigation*: Keeping `SELECT ... FOR UPDATE` within the transaction ensures no race conditions occur when marking running queries for cancellation.

## Migration Plan

1. Add `CancellationOutcome` and `request_cancellation` to `domain/query_execution/`.
2. Update `PostgresQueryExecutionRepository::cancel` to use domain transition method.
3. Update `QueryExecutionApplicationService` and test suites.
4. Run unit and architecture boundary verification.
