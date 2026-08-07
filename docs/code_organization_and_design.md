# Code Organization and Object-Oriented Design Guidelines

This document defines the architectural guidelines and design patterns required for the LearnSQL monorepo codebase. Every developer and AI coding agent working on this codebase **MUST** refer to and follow this documentation for every code implementation.

---

## 1. Architectural Architecture & Decoupling

The backend is built in Rust (`apps/api`) as a modular, testable web service. To prevent database details and SQL operations from leaking into the router, routes, or workflows, we strictly enforce a **Repository Pattern** to manage data access. 

All database operations (CRUD, complex updates, selections) **MUST** be abstractly decoupled from the business logic layers using Rust traits.

```mermaid
graph TD
    Router[Axum Routes / Handlers] -->|Calls Trait Methods| Trait[EntityRepository Trait]
    Trait -->|PostgreSQL Implementation| PostgresRepo[PostgresEntityRepository]
    PostgresRepo -->|SQLx Queries| Database[(PostgreSQL Database)]
```

---

## 2. The Repository Pattern Rules

Every entity requiring database persistence (such as workspaces, environments, raw assets, lake tables, query executions) must be modeled using the Repository Pattern:

1.  **Define a Trait (The Contract)**:
    Create a Rust trait in the `repositories/` module defining the contract for database operations. The trait should be async and implement `Send + Sync`.
2.  **Define a Concrete Postgres Implementation**:
    Provide a struct (e.g. `Postgres<Entity>Repository`) implementing the trait. This struct encapsulates the `sqlx::PgPool` or transaction references and writes raw queries/mapping.
3.  **Inject the Repository via AppState**:
    Add the trait to `AppState` as a thread-safe reference: `Arc<dyn EntityRepository>`. Route handlers should access the database exclusively through this reference.

---

## 3. Reference Implementations

### A. Repository Trait Declaration
Create the trait definition in `apps/api/src/repositories/<entity_name>.rs`:

```rust
use uuid::Uuid;
use crate::repositories::models::Workspace;

#[async_trait::async_trait]
pub trait WorkspaceRepository: Send + Sync {
    /// Retrieve list of all workspaces
    async fn list(&self) -> Result<Vec<Workspace>, sqlx::Error>;
    
    /// Find a workspace by ID
    async fn find(&self, id: Uuid) -> Result<Option<Workspace>, sqlx::Error>;
    
    /// Create a new workspace
    async fn create(&self, name: &str, description: Option<&str>) -> Result<Workspace, sqlx::Error>;
    
    /// Delete workspace and return details of associated files
    async fn delete(&self, id: Uuid) -> Result<Option<WorkspaceFiles>, sqlx::Error>;
}
```

### B. Concrete Postgres Implementation
Implement the trait using SQLx queries in the same repository file or a specialized module:

```rust
use sqlx::PgPool;

#[derive(Clone)]
pub struct PostgresWorkspaceRepository {
    pool: PgPool,
}

impl PostgresWorkspaceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl WorkspaceRepository for PostgresWorkspaceRepository {
    async fn list(&self) -> Result<Vec<Workspace>, sqlx::Error> {
        sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces ORDER BY created_at DESC")
            .fetch_all(&self.pool)
            .await
    }

    async fn find(&self, id: Uuid) -> Result<Option<Workspace>, sqlx::Error> {
        sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }
    
    // ... remaining trait implementations
}
```

### C. AppState Configuration
In `apps/api/src/lib.rs`, the repository is registered as a trait object:

```rust
pub struct AppState {
    pub pool: sqlx::PgPool,
    pub workspace_repo: Arc<dyn repositories::WorkspaceRepository>,
    // other repositories...
}
```

In `apps/api/src/main.rs`, compile the concrete implementation and pass it to the state:

```rust
let workspace_repo = Arc::new(learnsql_api::repositories::PostgresWorkspaceRepository::new(pool.clone()));
// ...
let app = routes::router(Arc::new(AppState {
    pool,
    workspace_repo,
    // ...
}));
```

### D. Axum Handler Usage
End-user routing handlers in `routes/` query data exclusively using the injected trait:

```rust
pub async fn list_workspaces(
    State(state): State<Arc<AppState>>,
) -> ApiResult<Json<Vec<Workspace>>> {
    state.workspace_repo.list()
        .await
        .map(Json)
        .map_err(internal_error)
}
```

---

## 4. Key Benefits of This Design

*   **Testability / Mockability**: Routes and business logic can be unit-tested without connecting to a live database by mocking the Repository Trait.
*   **Decoupled SQL Queries**: All queries and table metadata mapping (e.g. `FromRow`, SQL query syntax, index mappings) are encapsulated in repository implementations, leaving route modules cleaner and focused entirely on HTTP schema translation.
*   **Uniform Database Access**: Standardizes data mutations and queries under a common lifecycle.

---

## 5. Instruction to Future Developer Agents

> [!IMPORTANT]
> All AI coding agents (including Antigravity) working on the backend or database layers of this repository **MUST** adhere to the following rules:
>
> 1.  **Strict Repository Pattern**: Do not call `sqlx::query` or access database connections directly inside routers, route handlers (`routes/`), services, or workflow activities. Every database select, insert, update, or delete must be defined in a repository trait under `apps/api/src/repositories/` and implemented concretely.
> 2.  **Refer to This Documentation**: Review [docs/code_organization_and_design.md](file:///home/vicky/Documents/develop/learnsql/docs/code_organization_and_design.md) prior to introducing any schema change, route addition, or table update to align with this OOP design standard.
