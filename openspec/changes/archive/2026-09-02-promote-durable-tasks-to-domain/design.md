## Context

See `proposal.md - Why`. Currently, durable task identity, lifecycle states, and command representations are scattered between `apps/api/src/application/durable_tasks/`, `apps/api/src/application/ports/`, and `apps/api/src/domain/query_execution.rs`.

The domain layer must have zero dependencies on SQLx, Axum, Tokio, Temporal, filesystem, or serialization adapters. Application services and repository ports must coordinate use cases by directly accepting and returning rich domain entities (`TaskProjection`, `TaskCommand`, `TaskStatus`, `DurableTaskId`) without intermediary `*Record` DTOs.

## Goals / Non-Goals

**Goals:**
- Establish `apps/api/src/domain/tasks/` as the single source of truth for:
  - `DurableTaskKind` and `DurableTaskId` (with deterministic naming conventions).
  - `TaskStatus` and `DispatchStatus` (with guarded state-transition rules).
  - `TaskProjection` aggregate root managing projection state, progress, and terminal completion.
  - Strongly typed immutable `TaskCommand`s (with constructor validation and secret redaction).
- Direct Domain Repository Ports: `TaskProjectionRepository` and `TaskDispatchRepository` directly accept and return domain types (`TaskProjection`, `TaskDispatchEnvelope`).
- Eliminate anemic `TaskProjectionRecord` and `TaskDispatchRecord` DTOs.
- Keep domain modules completely decoupled from async runtimes, databases, and network transports.

**Non-Goals:**
- Altering database schema or migrations (the existing `workflow_dispatch_outbox` table remains unchanged).
- Modifying HTTP API or MCP protocol contracts.
- Rewriting Temporal workflow definitions or activity registration names.

## Architecture & Decisions

### Decision 1: Create `apps/api/src/domain/tasks/` Module Hierarchy

**Structure:**
- `apps/api/src/domain/tasks/identity.rs`: `DurableTaskKind`, `DurableTaskId`.
- `apps/api/src/domain/tasks/status.rs`: `TaskStatus`, `DispatchStatus`.
- `apps/api/src/domain/tasks/projection.rs`: `TaskProjection` aggregate root with lifecycle methods.
- `apps/api/src/domain/tasks/commands.rs`: `QueryExecutionCommand`, `DatasetReconciliationCommand`, `LakeIngestionCommand`, `WorkspaceLakeRefreshCommand`, `KaggleRawImportCommand`, `GoogleDriveRawImportCommand`, `DbtMaterializationCommand`.
- `apps/api/src/domain/tasks/mod.rs`: Re-exports all task types and transitional aliases.

### Decision 2: Direct Domain Repository Ports

Repository traits in `application/ports/task.rs` directly use domain entities:
```rust
#[async_trait::async_trait]
pub trait TaskProjectionRepository: Send + Sync {
    async fn find_task(&self, workspace_id: Uuid, task_id: &DurableTaskId) -> Result<Option<TaskProjection>, String>;
    async fn record_task(&self, projection: &TaskProjection) -> Result<(), String>;
    async fn update_status(&self, workspace_id: Uuid, task_id: &DurableTaskId, status: TaskStatus) -> Result<(), String>;
}
```
Infrastructure adapters (`PostgresTaskProjectionRepository`) map directly between SQLx rows and `TaskProjection`, eliminating intermediary `TaskProjectionRecord` DTOs.

### Decision 3: Guarded State Machines in `TaskStatus` & `DispatchStatus`

State transitions (e.g. from `Queued` to `Running`, or checking if a task is terminal) belong in the domain layer as pure methods (`can_transition_to`, `is_terminal`, `can_lease`). Application services call these methods before executing database updates or cancellation commands.

## Risks / Trade-offs

- **[Risk]** Broken imports across application services and tests.  
  *Mitigation*: Provide transitional re-exports in `application::durable_tasks::*` and `application::ports::*` and verify with `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
- **[Risk]** Accidental leakage of infrastructure types into `domain/tasks/`.  
  *Mitigation*: Verify using `python3 apps/api/tests/verify_architecture_boundaries.py` which checks that `domain/` contains zero forbidden imports.
