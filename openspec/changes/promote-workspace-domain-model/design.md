## Context

See `proposal.md - Why`. Currently, `apps/api/src/application/ports/workspace.rs` defines six `*Record` DTOs, while `apps/api/src/domain/workspaces.rs` contains only a minimal `Workspace` entity.

The domain layer must own complete workspace concepts without SQLx or Axum dependencies, and `WorkspaceRepository` in `application/ports/workspace.rs` must operate directly on these domain models.

## Goals / Non-Goals

**Goals:**
- Implement `User`, `Workspace`, `QueryEngine`, `StorageLocation`, `WorkspaceDetails`, and `WorkspaceDeletionInventory` in `domain/workspaces/`.
- Ensure `WorkspaceRepository` uses direct domain models without intermediary DTO wrappers.
- Update PostgreSQL adapters to map directly to domain types.

**Non-Goals:**
- Changing database schema or SQL queries in PostgreSQL.

## Decisions

### Decision 1: Domain Workspaces Module Layout

```rust
// domain/workspaces/user.rs
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

// domain/workspaces/workspace.rs
pub struct Workspace {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

// domain/workspaces/engine.rs
pub struct QueryEngine {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub engine_type: String,
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

// domain/workspaces/storage.rs
pub struct StorageLocation {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub engine_id: Option<Uuid>,
    pub name: String,
    pub storage_type: String,
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

// domain/workspaces/details.rs
pub struct WorkspaceDetails {
    pub workspace: Workspace,
    pub engines: Vec<QueryEngine>,
    pub storages: Vec<StorageLocation>,
}

// domain/workspaces/deletion.rs
pub struct WorkspaceDeletionInventory {
    pub raw_asset_ids: Vec<Uuid>,
    pub environment_ids: Vec<Uuid>,
}
```

### Decision 2: Direct Domain WorkspaceRepository Port

```rust
#[async_trait::async_trait]
pub trait WorkspaceRepository: Send + Sync {
    async fn default_user(&self) -> Result<Option<User>, String>;
    async fn list(&self) -> Result<Vec<Workspace>, String>;
    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Workspace>, String>;
    async fn create_for_user(
        &self,
        user_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Workspace, String>;
    async fn create_for_default_user(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<Workspace>, String>;
    async fn details(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDetails>, String>;
    async fn delete(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDeletionInventory>, String>;
    async fn seed_default_data(&self) -> Result<(), String>;
}
```

## Risks / Trade-offs

- **[Risk]** Updating references across routes and service tests.  
  *Mitigation*: Provide transitional type aliases in `application::ports::workspace` (`pub type WorkspaceRecord = Workspace;`, etc.).
