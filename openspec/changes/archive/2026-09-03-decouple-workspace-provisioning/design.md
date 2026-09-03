## Context

See proposal.md - Why.

## Goals / Non-Goals

**Goals:**
- Make `WorkspaceRepository` pure CRUD for `workspaces`, `query_engines`, `storages`, and `users`.
- Orchestrate default engine, storage, and environments in `WorkspaceApplicationService::create_workspace`.
- Move startup data seeding into `WorkspaceApplicationService`.
- Provide compensation on step failure during workspace creation.

**Non-Goals:**
- Modifying the underlying database schema or foreign keys.

## Decisions

### Decision 1: Split `create_for_user` into Entity CRUD Methods
Instead of a monolithic multi-table insert, `WorkspaceRepository` provides atomic CRUD methods:
```rust
async fn create_workspace(&self, user_id: Uuid, name: &str, description: Option<&str>) -> Result<Workspace, String>;
async fn create_query_engine(&self, workspace_id: Uuid, name: &str, engine_type: &str, config: serde_json::Value) -> Result<QueryEngine, String>;
async fn create_storage(&self, workspace_id: Uuid, engine_id: Option<Uuid>, name: &str, storage_type: &str, config: serde_json::Value) -> Result<StorageLocation, String>;
async fn create_user(&self, email: &str, name: &str) -> Result<User, String>;
```

### Decision 2: Orchestrate in `WorkspaceApplicationService`
`WorkspaceApplicationService::create_workspace`:
1. Validates workspace name with domain rule `validate_workspace_name`.
2. Resolves default user via `workspace_repo.default_user()`.
3. Calls `workspace_repo.create_workspace(user.id, &valid_name, description)`.
4. Calls `workspace_repo.create_query_engine(workspace.id, "Backend DuckDB Engine", "DUCKDB", ...)`.
5. Calls `workspace_repo.create_storage(workspace.id, Some(engine.id), "Backend File Storage", "BACKEND_FILE", ...)`.
6. If `environment_provisioning` is configured, calls `provisioning.ensure_defaults(workspace.id)`.
7. On failure at steps 4, 5, or 6, deletes the workspace via `workspace_repo.delete(workspace.id)`.

### Decision 3: Move `seed_default_data` to Application Service
`WorkspaceApplicationService::seed_default_data(&self)` checks if a default user exists; if not, creates the user and provisions `"Default Workspace"` via `self.create_workspace(...)`, ensuring full engine, storage, and environment provisioning.

## Risks / Trade-offs

- [Risk] Compensation on failure relies on `workspace_repo.delete(workspace.id)` cascading in PostgreSQL.
  → *Mitigation*: PostgreSQL foreign key constraints on `query_engines` and `storages` specify `ON DELETE CASCADE`.

## Migration Plan

1. Update `WorkspaceRepository` trait and `PostgresWorkspaceRepository` with atomic entity CRUD methods.
2. Refactor `WorkspaceApplicationService::create_workspace` and implement `seed_default_data`.
3. Update `main.rs` to call `workspace_service.seed_default_data()`.
4. Update unit test fakes and verify all tests.
