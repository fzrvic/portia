## Why

In `apps/api/src/application/ports/workspace.rs`, workspace data and relations are currently modeled as anemic DTOs: `UserRecord`, `WorkspaceRecord`, `QueryEngineRecord`, `StorageRecord`, `WorkspaceDetailsRecord`, and `WorkspaceFilesRecord`. `WorkspaceRepository` operates on these records rather than domain entities, causing serialization overhead and loose invariant enforcement across service boundaries.

Promoting workspaces to a dedicated rich domain module (`apps/api/src/domain/workspaces/`) establishes provider-neutral domain models, protects aggregate invariants (such as valid workspace names, slug generation, and deletion cleanup inventories), and enables direct domain repository ports.

## What Changes

- **Create `apps/api/src/domain/workspaces/` Hierarchy**:
  - `user.rs`: `User` entity with ID, email, name, and timestamps.
  - `workspace.rs`: `Workspace` aggregate root entity with constructor validation (`validate_workspace_name`), slug generation, and description normalization.
  - `engine.rs`: `QueryEngine` value object representing provisioned workspace query engines (`DUCKDB`).
  - `storage.rs`: `StorageLocation` value object representing storage targets (`BACKEND_FILE`, `S3`).
  - `details.rs`: `WorkspaceDetails` aggregate composition.
  - `deletion.rs`: `WorkspaceDeletionInventory` value object capturing raw assets and environments requiring storage cleanup upon workspace deletion.
  - `mod.rs`: Export all workspace domain models and update `domain/mod.rs`.
- **Direct Domain Ports in `application/ports/workspace.rs`**:
  - Update `WorkspaceRepository` trait to accept and return `Workspace`, `User`, `WorkspaceDetails`, and `WorkspaceDeletionInventory`.
  - Update `WorkspaceStorageCleaner` trait to use `WorkspaceDeletionInventory`.
  - Provide transitional type aliases (`UserRecord = User`, etc.) to prevent breaking external callers.
- **Infrastructure & Adapters**:
  - Update `infrastructure/postgres/workspace.rs` to map PostgreSQL rows directly to domain models.
  - Update `application/workspace.rs` and routes to orchestrate with domain types.

## Capabilities

### New Capabilities
<!-- Pure internal domain refactoring; no new capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/domain/workspaces/`, `apps/api/src/application/ports/workspace.rs`, `apps/api/src/infrastructure/postgres/workspace.rs`, `apps/api/src/application/workspace.rs`.
- **APIs & MCP**: Zero changes to HTTP endpoints or MCP tools.
- **Database**: No database migrations required.
