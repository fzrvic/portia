## Why

In `PostgresEnvironmentRepository`, the method `workspace_ids()` currently executes `SELECT id FROM workspaces`. This violates Domain-Driven Design and repository isolation:
- `EnvironmentRepository` is an adapter dedicated to persisting `DataEnvironment` entities.
- Querying the `workspaces` table creates an unnecessary cross-context dependency between Environment persistence and the Workspace domain.
- In `EnvironmentProvisioningService::reconcile_legacy_environments`, the application layer needs to iterate over workspaces to provision default environments. This coordination belongs in the application layer by injecting `WorkspaceRepository`, rather than by leaking foreign table queries into `EnvironmentRepository`.

## What Changes

- Inject `WorkspaceRepository` into `EnvironmentProvisioningService`.
- In `EnvironmentProvisioningService::reconcile_legacy_environments`, query workspaces using `workspace_repo.list()` instead of calling `repository.workspace_ids()`.
- Remove `workspace_ids()` from the `EnvironmentRepository` trait and `PostgresEnvironmentRepository`.
- Update application constructors and call sites in `main.rs`, `workspace.rs`, and `environment.rs`.

## Capabilities

### New Capabilities
<!-- None: Pure architectural refactor -->

### Modified Capabilities
<!-- None: Pure architectural refactor -->

## Impact

- **Affected Modules**:
  - `apps/api/src/application/ports/environment.rs`
  - `apps/api/src/infrastructure/postgres/environment.rs`
  - `apps/api/src/application/environment_provisioning.rs`
  - `apps/api/src/application/environment.rs`
  - `apps/api/src/application/workspace.rs`
  - `apps/api/src/main.rs`
- **External Contracts**:
  - Public HTTP API and MCP interfaces are unaffected.
- **Database**:
  - No database migrations or schema alterations.
