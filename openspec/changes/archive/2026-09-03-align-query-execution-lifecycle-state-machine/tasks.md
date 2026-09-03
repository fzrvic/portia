## 1. Domain Aggregate State Transitions

- [x] 1.1 Add `CancellationOutcome` enum and `QueryExecution::request_cancellation` method with unit tests in `apps/api/src/domain/query_execution/aggregate.rs`.
- [x] 1.2 Re-export `CancellationOutcome` in `apps/api/src/domain/query_execution/mod.rs`.

## 2. Repository and Application Alignment

- [x] 2.1 Refactor `PostgresQueryExecutionRepository::cancel` in `apps/api/src/infrastructure/postgres/query_execution.rs` to delegate state transition logic to `QueryExecution::request_cancellation`.
- [x] 2.2 Add unit tests for `QueryExecutionApplicationService::cancel_execution` in `apps/api/src/application/query_execution.rs`.

## 3. Verification

- [x] 3.1 Verify architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
