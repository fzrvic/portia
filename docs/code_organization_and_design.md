# Code Organization and Modular Architecture Guidelines

This document defines the architectural guidelines, module boundaries, and design patterns required for the LearnSQL backend (`apps/api`). Every developer and AI coding agent working on this codebase **MUST** follow this documentation for every feature and code implementation.

---

## 1. Architectural Overview

The backend is built in Rust (`apps/api`) as a single crate (`learnsql-api`) organized into **vertical feature modules** (`src/modules/`) and **shared cross-cutting utilities** (`src/shared/`):

```mermaid
graph TD
    subgraph Entrypoints & Delivery
        Routes[src/routes/mod.rs - Router Composition]
        MCP[src/mcp/ - MCP Server & Tool Router]
        Workflows[src/workflows/ - Temporal Workflows & Activities]
    end

    subgraph Feature Modules [src/modules/<feature>/]
        ModDelivery[routes.rs & mcp.rs]
        ModService[service.rs - Use-Case Services]
        ModModel[model.rs - Entities, Value Objects & Invariants]
        ModRepo[repository.rs - Repository Traits & Postgres Adapters]
    end

    subgraph Shared [src/shared/]
        SharedError[error.rs]
        SharedObs[observability.rs]
        SharedSchema[schema.rs]
        SharedSql[sql_engine/]
        SharedStorage[storage/]
        SharedTemporal[temporal/]
        SharedWorkload[workload.rs]
    end

    Routes --> ModDelivery
    MCP --> ModDelivery
    Workflows --> ModService
    ModDelivery --> ModService
    ModService --> ModModel
    ModService --> ModRepo
    ModService --> Shared
    ModRepo --> Shared
```

---

## 2. Directory Layout & Responsibilities

### A. Feature Modules (`apps/api/src/modules/`)
Current feature modules: `workspaces`, `environments`, `query_execution`, `raw_assets`, `lake`, `datasets`, `dbt`, `jobs`.

Each feature module follows a consistent internal layout:
- `mod.rs`: Public API surface re-exporting the module's models, repository traits/impls, services, and `router()`.
- `model.rs` (or `model/`): Domain entities, value objects, validation helpers, and invariants. Must **not** depend on Axum, RMCP, `sqlx::query*`, `sqlx::PgPool`, or Temporal SDK.
- `repository.rs` (or `repository/`): Co-located repository trait(s) (with `#[cfg_attr(test, mockall::automock)]`) and concrete `Postgres*Repository` implementation(s). Trait methods return persistence-agnostic types (`Result<T, String>` or domain error enums), never `sqlx::Error`.
- `service.rs`: Application use-case services coordinating models, repository trait objects (`Arc<dyn ...>`), and shared utilities. Must **not** depend on Axum, RMCP, `sqlx::query*`, or `sqlx::PgPool`.
- `routes.rs`: Axum HTTP route handlers translating HTTP payloads to service calls. Must **not** execute `sqlx::query*`.
- `mcp.rs`: MCP tool/resource handler functions delegating from `src/mcp/tools/`. Must **not** execute `sqlx::query*`.

### B. Shared Utilities (`apps/api/src/shared/`)
- `error.rs`: Shared HTTP/MCP error conversion helpers.
- `observability.rs`: Prometheus metrics and HTTP request telemetry middleware.
- `schema.rs`: Shared relation/column schema types.
- `sql_engine/`: DuckDB and SQLite query drivers, lake catalog engine, database provisioner, and reconciliation engine.
- `storage/`: S3 object storage (`S3ObjectStore`), local raw file storage, and workspace storage cleanup.
- `temporal/`: Temporal client, durable task identity/status/commands/projections, workflow dispatch outbox, and cancellation/reconciliation services.
- `workload.rs`: Concurrency workload limiter and permit abstractions.

### C. Delivery & Workflow Entrypoints
- `src/routes/mod.rs`: Shared `ApiError`/`ApiResult` helpers and top-level router composing each module's `router()`.
- `src/mcp/`: MCP server setup, transport, shared types, and `tools/` delegating to module `mcp.rs` handlers.
- `src/workflows/`: Temporal workflow definitions and `activities/` delegating to module services and `TaskContext`.

---

## 3. Reference Implementation Pattern

### Co-located Repository Trait & Postgres Implementation (`modules/<feature>/repository.rs`)
```rust
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[cfg_attr(test, mockall::automock)]
#[async_trait::async_trait]
pub trait WorkspaceRepository: Send + Sync {
    async fn list(&self) -> Result<Vec<Workspace>, String>;
    async fn find(&self, id: Uuid) -> Result<Option<Workspace>, String>;
}

#[derive(Clone)]
pub struct PostgresWorkspaceRepository {
    pool: PgPool,
}
```

---

## 4. Boundary Enforcement

Architecture boundaries are verified automatically in both Rust and Python:
- Rust unit tests: `apps/api/src/architecture_tests.rs` (run via `cargo test` in `apps/api`)
- Python verifier: `python3 apps/api/tests/verify_architecture_boundaries.py`


## Delivery adapter organization

HTTP adapters live in `apps/api/src/routes/<feature>.rs`; MCP handlers live in `apps/api/src/mcp/tools/`. Feature modules own models, repositories, services, and business helpers only. This supersedes earlier instructions to co-locate routes.rs and mcp.rs inside feature modules. Delivery depends on feature modules; feature modules must not depend on routes or MCP.

Repository organization: lake, raw_assets, datasets, and query_execution use feature-owned repository/ directories with private contract and adapter modules and stable public re-exports. Contracts must not import SQLx or concrete infrastructure adapters.

Repository files and directories contain record persistence contracts, database adapters, row mappings, and persistence errors only. Workflow launchers, execution, importers, catalog management, artifact storage, cleanup, and provisioning belong to named feature-level capability files.

Background work is feature-owned: raw_assets owns provider imports, lake owns ingestion and change outbox persistence, lake_refresh owns refresh coordination and state, query_execution owns query jobs and notifications. Shared JobStatus lives in shared/job_status.rs. modules/jobs is retired.
