## Context

See proposal.md - Why.

## Goals / Non-Goals

**Goals:**
- Eliminate cross-context queries on `workspaces` table from `EnvironmentRepository` and `PostgresEnvironmentRepository`.
- Keep `EnvironmentRepository` strictly scoped to `DataEnvironment` entities.
- Coordinate workspace iteration in `EnvironmentProvisioningService` via `WorkspaceRepository`.

**Non-Goals:**
- Removing `legacy_workspace_ids()` or `delete_legacy()`, which only query `data_environments` table for deprecated `LOCAL` provider types.

## Decisions

### Decision 1: Inject `WorkspaceRepository` into `EnvironmentProvisioningService`
`EnvironmentProvisioningService` needs to know which workspaces exist to reconcile default environments. `WorkspaceRepository::list` provides this information cleanly without leaking foreign queries into `EnvironmentRepository`.

Constructor signature:
```rust
pub fn new(
    repository: Arc<dyn EnvironmentRepository>,
    provisioner: Arc<dyn EnvironmentDatabaseProvisioner>,
    workspace_repo: Arc<dyn WorkspaceRepository>,
) -> Self
```

### Decision 2: Remove `workspace_ids()` from `EnvironmentRepository` Port
`EnvironmentRepository::workspace_ids` is deleted from `application/ports/environment.rs` and its concrete implementation in `infrastructure/postgres/environment.rs`.

## Risks / Trade-offs

- [Risk] Missing workspace injection in test fakes.
  → *Mitigation*: Provide a simple fake/mock workspace repository in `environment_provisioning::tests`.

## Migration Plan

1. Remove `workspace_ids()` from `EnvironmentRepository` and `PostgresEnvironmentRepository`.
2. Add `workspace_repo: Arc<dyn WorkspaceRepository>` to `EnvironmentProvisioningService`.
3. Update `main.rs`, `workspace.rs`, `environment.rs`, and tests to pass `workspace_repo`.
4. Run boundary and unit test suites.
