## Why

In `PostgresWorkspaceRepository::create_for_user`, the repository currently inserts into three distinct tables (`workspaces`, `query_engines`, and `storages`) within a single database transaction. This hard-codes business provisioning decisions (such as creating a default `"Backend DuckDB Engine"` and `"Backend File Storage"`) directly inside the persistence adapter.
Furthermore, use-case workflows such as `create_for_default_user` and startup bootstrapping (`seed_default_data`) were placed on the `WorkspaceRepository` trait rather than in `WorkspaceApplicationService`.

Refactoring this multi-entity provisioning to `WorkspaceApplicationService` ensures that:
- Repositories remain focused on single-aggregate/entity CRUD operations.
- Workspace initialization (workspace, engine, storage, and environments) is explicitly coordinated in the application layer with uniform compensation on failure.
- Startup seeding is handled as an application use case.

## What Changes

- Update `WorkspaceRepository` port:
  - Add `create_workspace(&self, user_id: Uuid, name: &str, description: Option<&str>) -> Result<Workspace, String>`
  - Add `create_query_engine(&self, workspace_id: Uuid, name: &str, engine_type: &str, config: serde_json::Value) -> Result<QueryEngine, String>`
  - Add `create_storage(&self, workspace_id: Uuid, engine_id: Option<Uuid>, name: &str, storage_type: &str, config: serde_json::Value) -> Result<StorageLocation, String>`
  - Add `create_user(&self, email: &str, name: &str) -> Result<User, String>`
  - Remove `create_for_user`, `create_for_default_user`, and `seed_default_data` from `WorkspaceRepository` trait and `PostgresWorkspaceRepository`.
- Update `WorkspaceApplicationService`:
  - Orchestrate workspace, engine, storage, and environment provisioning in `create_workspace` with compensation on failure.
  - Implement `seed_default_data(&self) -> Result<(), String>` in `WorkspaceApplicationService`.
- Update callers (`main.rs`, tests).

## Capabilities

### New Capabilities
<!-- None: Pure architectural refactor -->

### Modified Capabilities
<!-- None: Pure architectural refactor -->

## Impact

- **Affected Modules**:
  - `apps/api/src/application/ports/workspace.rs`
  - `apps/api/src/infrastructure/postgres/workspace.rs`
  - `apps/api/src/application/workspace.rs`
  - `apps/api/src/main.rs`
- **External Contracts**:
  - Public HTTP API and MCP interfaces are unaffected.
- **Database**:
  - No database migrations or schema alterations.
