## 1. Domain Task Models

- [x] 1.1 Create `apps/api/src/domain/tasks/identity.rs` with `DurableTaskKind` and `DurableTaskId` value objects; verify with unit tests.
- [x] 1.2 Create `apps/api/src/domain/tasks/status.rs` with `TaskStatus` and `DispatchStatus` state machines and transition guards; verify with unit tests.
- [x] 1.3 Create `apps/api/src/domain/tasks/projection.rs` defining `TaskProjection` aggregate root with lifecycle transitions; verify with unit tests.
- [x] 1.4 Create `apps/api/src/domain/tasks/commands.rs` defining strongly typed task command models with secret redaction; verify with unit tests.
- [x] 1.5 Export task models in `apps/api/src/domain/tasks/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::tasks::`.

## 2. Direct Domain Repository Ports and Application Migration

- [x] 2.1 Update `apps/api/src/application/ports/task.rs` to use `TaskProjection` and `DurableTaskId` directly in repository traits, eliminating `TaskProjectionRecord`.
- [x] 2.2 Update `apps/api/src/infrastructure/postgres/task_dispatch.rs` and task repositories to map directly between PostgreSQL rows and `TaskProjection` / `TaskDispatchEnvelope`.
- [x] 2.3 Update `apps/api/src/application/durable_tasks/` and services to orchestrate with domain task models and commands.

## 3. Architecture and Verification

- [x] 3.1 Verify zero forbidden framework/persistence imports in `domain/tasks/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets` and `python3 apps/api/tests/verify_task_projection_contract.py`.
