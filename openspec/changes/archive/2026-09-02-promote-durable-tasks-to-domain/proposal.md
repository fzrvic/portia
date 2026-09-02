## Why

The LearnSQL domain layer (`apps/api/src/domain/`) is currently thin, while core business concepts governing asynchronous work—such as task identities, deterministic execution mappings, lifecycle status state machines, and validated immutable task commands—are placed in `apps/api/src/application/durable_tasks/` and `apps/api/src/application/ports/`.

Promoting these concepts into a dedicated `domain/tasks/` module establishes a rich, provider-neutral domain model for durable asynchronous operations. It enforces validation invariants at creation time, centralizes status state-transition rules, and allows domain logic to be verified with fast, zero-dependency unit tests while maintaining strict DDD layer boundaries.

## What Changes

- **Create `apps/api/src/domain/tasks/`**:
  - `identity.rs`: Move `DurableTaskKind` and `DurableTaskId` with deterministic workflow ID mappings into the domain layer.
  - `status.rs`: Define `TaskStatus` and `DispatchStatus` with transition guards (`can_transition_to`, `is_terminal`, `can_lease`).
  - `commands.rs`: Define immutable domain command value objects (`QueryExecutionCommand`, `DatasetReconciliationCommand`, `LakeIngestionCommand`, `WorkspaceLakeRefreshCommand`, `KaggleRawImportCommand`, `GoogleDriveRawImportCommand`, `DbtMaterializationCommand`) with strict validation and credential safety invariants.
- **Refactor Application & Port Layers**:
  - Update `application::ports` and `application::durable_tasks` services to consume domain task models.
  - Re-export domain task types from `application::durable_tasks` for backward compatibility where appropriate.
- **Architectural Verifications**:
  - Verify that `domain/tasks/` has zero dependencies on Axum, SQLx, Tokio, Temporal, or filesystem/infrastructure libraries.
  - Run the full suite of unit and architecture verifiers (`cargo test`, `python3 apps/api/tests/verify_architecture_boundaries.py`).

## Capabilities

### New Capabilities
<!-- No new business capabilities introduced; internal DDD architectural promotion -->

### Modified Capabilities
<!-- No requirement changes to existing external capabilities -->

## Impact

- **Affected Code**: `apps/api/src/domain/`, `apps/api/src/application/durable_tasks/`, `apps/api/src/application/ports/`, and workflow activity adapters.
- **APIs & MCP**: No changes to HTTP endpoints, OpenAPI schemas, MCP tools, or JSON payloads.
- **Temporal & Database**: No schema changes, no migration required, deterministic workflow ID strings and outbox payloads remain 100% compatible.
