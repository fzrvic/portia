## 1. Domain Query Execution Models

- [x] 1.1 Create `apps/api/src/domain/query_execution/status.rs` and `purpose.rs` defining `ExecutionStatus` and `QueryPurpose` state machines; verify with unit tests.
- [x] 1.2 Create `apps/api/src/domain/query_execution/task.rs` and `aggregate.rs` defining `QueryExecutionTask` and `QueryExecution` aggregate root with guarded lifecycle transitions; verify with unit tests.
- [x] 1.3 Export all models in `apps/api/src/domain/query_execution/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::query_execution::`.

## 2. Direct Domain Ports and Application Migration

- [x] 2.1 Update `apps/api/src/application/ports/query_execution.rs` to use `QueryExecution` and `QueryExecutionTask` directly in `QueryExecutionRepository` trait methods, eliminating `*Record` structs while providing type aliases.
- [x] 2.2 Update `apps/api/src/infrastructure/postgres/query_execution.rs` to map PostgreSQL rows directly to `QueryExecution`.
- [x] 2.3 Update `apps/api/src/application/query_execution.rs` and `application/query_execution_runner.rs` to orchestrate with `QueryExecution`.

## 3. Architecture and Verification

- [x] 3.1 Verify zero forbidden framework/persistence imports in `domain/query_execution/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
