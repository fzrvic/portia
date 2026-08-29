# Code Organization, Domain-Driven Design (DDD), and Hexagonal Architecture Guidelines

This document defines the architectural guidelines, module boundaries, and design patterns required for the LearnSQL monorepo codebase. Every developer and AI coding agent working on this codebase **MUST** follow this documentation for every feature and code implementation.

---

## 1. Architectural Overview & Layer Decoupling

The backend is built in Rust (`apps/api`) following **Domain-Driven Design (DDD)** and **Hexagonal (Ports and Adapters)** architecture. Dependencies point strictly inward toward the Domain and Application layers:

```mermaid
graph TD
    subgraph Delivery & Orchestration Layer
        HTTPRoutes[Axum HTTP Routes]
        MCPServer[MCP Server Tools & Resources]
        TemporalActivities[Temporal Workflow Activities]
    end

    subgraph Application Layer
        AppServices[Application Use-Case Services]
        AppPorts[Application Ports & Traits]
    end

    subgraph Domain Layer
        DomainEntities[Entities, Value Objects & Invariants]
    end

    subgraph Infrastructure Layer
        PostgresAdapters[Postgres SQLx Repositories]
        DuckDbAdapters[DuckDB / SQLite SQL Engines]
        StorageAdapters[S3 Object Store & Local Raw Storage]
        ObservabilityAdapters[Prometheus Telemetry Recorder]
        TemporalAdapters[Temporal Client & Workflow Starters]
    end

    HTTPRoutes --> AppServices
    MCPServer --> AppServices
    TemporalActivities --> AppPorts

    AppServices --> DomainEntities
    AppServices --> AppPorts

    PostgresAdapters -.->|implements| AppPorts
    DuckDbAdapters -.->|implements| AppPorts
    StorageAdapters -.->|implements| AppPorts
    ObservabilityAdapters -.->|implements| AppPorts
    TemporalAdapters -.->|implements| AppPorts
```

---

## 2. Layer Responsibilities & Rules

### A. Domain Layer (`apps/api/src/domain/`)
- Contains pure business models, entities, value objects, and domain invariants (e.g., dbt models, revision status, dataset naming, raw asset formats, lake refresh scopes).
- **Rule**: The domain layer has **zero external dependencies** (no Axum, SQLx, RMCP, Temporal, S3, filesystem, DuckDB, or SQLite).

### B. Application Layer (`apps/api/src/application/`)
- **Use-Case Services**: Coordinate business use cases (e.g., `WorkspaceService`, `RawAssetService`, `LakeService`, `QueryExecutionService`, `DbtRetentionService`, `LakeChangeDispatcher`).
- **Application Ports (`apps/api/src/application/ports/`)**:
  - Define interfaces/traits for repositories, storage, query execution, import drivers, and telemetry.
  - Port trait methods return persistence-agnostic domain/application types (e.g. `Result<T, String>` or `Result<T, DbtRepositoryError>`), **never `sqlx::Error` or vendor SDK types**.

### C. Infrastructure Layer (`apps/api/src/infrastructure/`)
- Concrete adapters implementing application ports:
  - `infrastructure/postgres/`: SQLx database persistence and row mappings (`FromRow` on private row structs only).
  - `infrastructure/duckdb/`: DuckDB catalog management, SQLite schema inspection, query execution, and database reconciliation.
  - `infrastructure/storage/`: S3 object storage (`S3ObjectStore`), local raw storage, and dbt project stores.
  - `infrastructure/imports/`: Kaggle and Google Drive import drivers.
  - `infrastructure/observability.rs`: Prometheus metrics recording.
  - `infrastructure/temporal/`: Temporal client and workflow starters.

### D. Delivery & Workflow Layers (`routes/`, `mcp/`, `workflows/activities/`)
- **Strict Decoupling Rule**: Route handlers, MCP tools, and Temporal activities **MUST NOT import from `crate::infrastructure`**.
- Delivery handlers translate HTTP / MCP protocol requests to application commands and invoke application services.
- Temporal activities receive injected trait objects via `JobActivities`.

---

## 3. Reference Implementations

### A. Application Port Declaration (`apps/api/src/application/ports/workspace.rs`)
```rust
use uuid::Uuid;

#[async_trait::async_trait]
pub trait WorkspaceRepository: Send + Sync {
    async fn list(&self) -> Result<Vec<WorkspaceRecord>, String>;
    async fn find(&self, id: Uuid) -> Result<Option<WorkspaceRecord>, String>;
    async fn create(&self, id: Uuid, name: &str, description: Option<&str>) -> Result<WorkspaceRecord, String>;
    async fn delete(&self, id: Uuid) -> Result<Option<WorkspaceFilesRecord>, String>;
}
```

### B. Concrete PostgreSQL Implementation (`apps/api/src/infrastructure/postgres/workspace.rs`)
```rust
use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use crate::application::ports::workspace::{WorkspaceRecord, WorkspaceRepository};

#[derive(FromRow)]
struct WorkspaceRow {
    id: Uuid,
    name: String,
    description: Option<String>,
}

impl From<WorkspaceRow> for WorkspaceRecord {
    fn from(row: WorkspaceRow) -> Self {
        Self { id: row.id, name: row.name, description: row.description }
    }
}

pub struct PostgresWorkspaceRepository {
    pool: PgPool,
}

#[async_trait::async_trait]
impl WorkspaceRepository for PostgresWorkspaceRepository {
    async fn list(&self) -> Result<Vec<WorkspaceRecord>, String> {
        let rows = sqlx::query_as::<_, WorkspaceRow>("SELECT * FROM workspaces ORDER BY created_at DESC")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(rows.into_iter().map(Into::into).collect())
    }
}
```

### C. Application Service (`apps/api/src/application/workspace.rs`)
```rust
use std::sync::Arc;
use uuid::Uuid;
use crate::application::ports::workspace::{WorkspaceRecord, WorkspaceRepository, WorkspaceStorageCleaner};

pub struct WorkspaceService {
    workspace_repo: Arc<dyn WorkspaceRepository>,
    storage_cleaner: Arc<dyn WorkspaceStorageCleaner>,
}

impl WorkspaceService {
    pub async fn create_workspace(&self, name: &str, description: Option<&str>) -> Result<WorkspaceRecord, String> {
        if name.trim().is_empty() {
            return Err("Workspace name cannot be empty".to_string());
        }
        self.workspace_repo.create(Uuid::new_v4(), name.trim(), description).await
    }
}
```

### D. Axum Route Handler (`apps/api/src/routes/workspace.rs`)
```rust
use axum::{extract::State, Json};
use std::sync::Arc;
use crate::{AppState, application::workspace::WorkspaceService};

pub async fn list_workspaces(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<WorkspaceResponse>>, (StatusCode, String)> {
    let service = WorkspaceService::new(state.workspace_repo.clone(), state.workspace_cleaner.clone());
    let workspaces = service.list_workspaces().await.map_err(internal_error)?;
    Ok(Json(workspaces.into_iter().map(Into::into).collect()))
}
```

---

## 4. Key Architectural Invariants

*   **Testability / Mockability**: Application services and routes are 100% unit-testable in-memory without live databases or S3 buckets by injecting trait mock implementations.
*   **Enforced Boundaries**: Automated boundary tests (`architecture_tests.rs` and `verify_architecture_boundaries.py`) continuously verify that inner layers have zero infrastructure dependencies.
*   **Uniform Composition Roots**: Concrete adapter construction is strictly confined to `main.rs` and `bin/worker.rs`.

