> Delivery placement is superseded: HTTP adapters belong in src/routes/ and MCP implementations in src/mcp/tools/.

# `apps/api` Modular Architecture Refactoring Plan

## Status and Scope

**Status:** Approved design plan — ready for phased execution.

**Scope:**
- **In scope:** `apps/api` Rust backend (`src/`, `tests/verify_architecture_boundaries.py`), plus architectural documentation (`docs/code_organization_and_design.md`, `AGENTS.md`, `GEMINI.md`).
- **Out of scope:** `apps/web`, `apps/dbt-runner`, database schemas/migrations, public HTTP/MCP contracts, and Temporal workflow IDs/task queues (behavior-preserving refactor).

---

## Goal

Refactor `apps/api` from its current horizontal **Domain-Driven Design (DDD) / Hexagonal (Ports & Adapters)** layout (`domain/`, `application/`, `application/ports/`, `infrastructure/`, `routes/`, `mcp/`, `workflows/`) into a **vertical, feature-modular architecture** within the existing `learnsql-api` crate:

1. **Reusable shared packages (`src/shared/`)** — cross-cutting technical capabilities (`error`, `observability`, `schema`, `workload`, `storage/`, `sql_engine/`, `temporal/`).
2. **Cohesive feature packages (`src/modules/`)** — vertical business modules (`workspaces`, `environments`, `raw_assets`, `lake`, `datasets`, `dbt`, `query_execution`, `jobs`), where each module folder contains its own models, co-located repository trait + Postgres implementation, service logic, HTTP routes, and MCP tool handlers as focused files.
3. **Thin protocol & orchestration hosts** (`lib.rs`, `main.rs`, `bin/worker.rs`, `routes/mod.rs`, `mcp/`, `workflows/`) that assemble and expose the modules without multi-layer DDD boilerplate.

### Context & Motivation
Currently, a single feature such as `workspaces` is scattered across 6 horizontal directories (`domain/workspaces/*`, `application/ports/workspace.rs`, `application/workspace.rs`, `infrastructure/postgres/workspace.rs`, `infrastructure/storage/workspace_cleaner.rs`, `routes/workspaces.rs`, `mcp/tools/workspace.rs`). Consolidating each feature into a vertical module eliminates cross-directory navigation, removes transitional type aliases (`WorkspaceRecord` → `Workspace`), eliminates duplicate `*Row` → domain mapping structs where columns match 1:1, and shrinks `AppState` from 25+ individual trait objects to cohesive module services and shared clients.

---

## Confirmed Architecture Decisions

1. **Single Cargo Crate (`src/shared/` + `src/modules/`)**: Keep `apps/api` as a single `learnsql-api` crate using Rust module packages, avoiding multi-crate workspace linking overhead and circular-dependency friction with `AppState`, Axum, and RMCP.
2. **Co-located Traits + Postgres Implementations (`repository.rs`)**: Keep `#[cfg_attr(test, mockall::automock)]` repository traits co-located with `Postgres*Repository` implementations inside each module's `repository.rs`. This removes horizontal DDD layer sprawl while preserving all existing `mockall` unit tests (~39 files) without requiring a live PostgreSQL instance during `cargo test`.
3. **Feature-Owned Delivery Files (`routes.rs` & `mcp.rs`)**: Move HTTP handlers (`routes.rs`) and MCP tool implementations (`mcp.rs`) inside each feature module (`src/modules/<feature>/`). `src/routes/mod.rs` composes module routers, and `src/mcp/server.rs` retains the single `#[tool_router]` host required by `rmcp` while delegating tool bodies to each module's `mcp.rs`.
4. **Full Alignment of Rules, Docs & Boundary Tests**: Rewrite `apps/api/src/architecture_tests.rs` and `apps/api/tests/verify_architecture_boundaries.py` to enforce modular boundaries instead of DDD layers, and update `AGENTS.md`, `GEMINI.md`, and `docs/code_organization_and_design.md`.

### Breaking the `workspaces` ↔ `environments` Dependency Cycle
Currently, `WorkspaceApplicationService` depends on `EnvironmentProvisioningService`, while `EnvironmentProvisioningService` depends on `Arc<dyn WorkspaceRepository>` solely to list workspaces during startup seeding (`provision_stable_databases`). In the modular layout, `workspaces` depends one-way on `environments` (to provision a workspace's default environment), while `environments::provisioning` accepts workspace metadata passed from `main.rs` (or queries workspace IDs directly) so there is **zero cyclic dependency** between `workspaces` and `environments`.

---

## Target Architecture & Cross-Module Dependency Flow

```mermaid
graph TD
    subgraph Entry["Binaries & Protocol Hosts"]
        Main["main.rs / AppState"]
        Worker["bin/worker.rs"]
        Routes["routes/mod.rs (Router composition)"]
        MCP["mcp/ (RMCP ToolRouter, Resources, Tasks)"]
        WF["workflows/ (Temporal Workflows & JobActivities)"]
    end

    subgraph Modules["src/modules/ (Vertical Feature Packages)"]
        WS["workspaces"]
        ENV["environments"]
        RAW["raw_assets"]
        LAKE["lake"]
        DS["datasets"]
        DBT["dbt"]
        QE["query_execution"]
        JOBS["jobs"]
    end

    subgraph Shared["src/shared/ (Reusable Technical Packages)"]
        ERR["error.rs"]
        SCHEMA["schema.rs (RelationSchema)"]
        OBS["observability.rs"]
        WORKLOAD["workload.rs"]
        STORAGE["storage/ (S3, local raw, cleaner)"]
        SQL["sql_engine/ (DuckDB, SQLite)"]
        TEMP["temporal/ (Client, identity, outbox)"]
    end

    Main --> Modules
    Worker --> WF
    Worker --> Modules
    Routes --> Modules
    MCP --> Modules
    WF --> Modules

    WS --> ENV
    DS --> LAKE
    DS --> ENV
    DBT --> LAKE
    DBT --> ENV
    LAKE --> RAW
    QE --> ENV
    QE --> LAKE
    RAW --> JOBS
    LAKE --> JOBS
    DS --> JOBS
    DBT --> JOBS
    QE --> JOBS

    Modules --> Shared
```

---

## File Mapping (Current → Target)

### 1. Reusable Shared Packages (`apps/api/src/shared/`)

| Current Location | Target Location | Contents |
| :--- | :--- | :--- |
| `routes/error.rs`, `mcp/error.rs` | `shared/error.rs` | Unified `ApiError`, `McpError` mapping helpers |
| `domain/data_schema.rs` | `shared/schema.rs` | `RelationSchema`, `RelationColumn` |
| `infrastructure/observability.rs`, `application/ports/observability.rs` | `shared/observability.rs` | Prometheus metrics + Axum HTTP middleware |
| `domain/workload/*`, `application/workload_limiter.rs`, `application/ports/workload_limiter.rs`, `infrastructure/workload_limiter.rs` | `shared/workload.rs` | `WorkloadClass`, `Budget`, `Lease`, `WorkloadLimiter` |
| `infrastructure/storage/{mod,object_storage,raw,raw_manager,workspace_cleaner}.rs`, `application/ports/object_store.rs` | `shared/storage/{mod,object_storage,local_raw,workspace_cleaner}.rs` | `ObjectStore` trait, `S3ObjectStore`, local raw file helpers, workspace storage cleaner |
| `infrastructure/duckdb/sql_engine/*`, `infrastructure/duckdb/environment_database.rs` | `shared/sql_engine/{mod,duckdb,sqlite}.rs` | `SqlEngine` / `EnvironmentDatabaseProvisioner` / `EnvironmentSchemaInspector` + DuckDB & SQLite drivers |
| `infrastructure/temporal/client.rs`, `workflows/workflow_identity.rs`, `application/ports/{workflow_execution,task_dispatch}.rs`, `application/durable_tasks/{dispatch,identity}.rs`, `infrastructure/postgres/task_dispatch.rs` | `shared/temporal/{mod,client,identity,dispatch}.rs` | `TemporalClient`, workflow identity builders, `WorkflowDispatchOutboxRepository` + `DurableTaskDispatchService` |

### 2. Feature Modules (`apps/api/src/modules/`)

| Current Locations | Target Package (`src/modules/...`) | Cohesive Files |
| :--- | :--- | :--- |
| `domain/workspaces/*`, `application/workspace.rs`, `application/ports/workspace.rs`, `infrastructure/postgres/workspace.rs`, `routes/workspaces.rs`, `mcp/tools/workspace.rs` | `modules/workspaces/` | `mod.rs`, `model.rs`, `repository.rs`, `service.rs`, `routes.rs`, `mcp.rs` |
| `domain/environments/*`, `application/{environment,environment_provisioning}.rs`, `application/ports/environment.rs`, `infrastructure/postgres/environment.rs`, `routes/environments.rs`, `mcp/tools/environment.rs` | `modules/environments/` | `mod.rs`, `model.rs`, `repository.rs`, `provisioning.rs`, `service.rs`, `routes.rs`, `mcp.rs` |
| `domain/raw_assets/*`, `application/{raw_asset,raw_import/*}.rs`, `application/ports/{raw,raw_job,google_drive_job,import_progress}.rs`, `infrastructure/postgres/{raw,raw_job,google_drive_job}.rs`, `infrastructure/imports/{kaggle,google_drive}.rs`, `routes/raw.rs`, `mcp/tools/raw.rs` | `modules/raw_assets/` | `mod.rs`, `model.rs`, `repository.rs`, `service.rs`, `kaggle.rs`, `google_drive.rs`, `routes.rs`, `mcp.rs` |
| `domain/lake/*`, `domain/lake_refresh_scope.rs`, `application/{lake,lake_ingestion,lake_change_dispatcher,workspace_lake_refresh}.rs`, `application/ports/{lake,lake_change_outbox,workspace_lake_refresh}.rs`, `infrastructure/postgres/{lake,lake_job,lake_change_outbox,workspace_lake_refresh}.rs`, `infrastructure/duckdb/{lake,lake_engine}.rs`, `routes/lake.rs`, `mcp/tools/lake.rs` | `modules/lake/` | `mod.rs`, `model.rs`, `repository.rs`, `catalog.rs`, `ingestion.rs`, `outbox.rs`, `refresh.rs`, `service.rs`, `routes.rs`, `mcp.rs` |
| `domain/datasets/*`, `application/{dataset,dataset_reconciliation}.rs`, `application/ports/dataset.rs`, `infrastructure/postgres/{dataset,dataset_job}.rs`, `infrastructure/duckdb/{reconciliation,reconciliation_engine}.rs`, `routes/datasets.rs`, `mcp/tools/dataset.rs` | `modules/datasets/` | `mod.rs`, `model.rs`, `repository.rs`, `reconciliation.rs`, `service.rs`, `routes.rs`, `mcp.rs` |
| `domain/dbt/*`, `application/{dbt,dbt_materialization,dbt_lake_promotion,dbt_retention}.rs`, `application/ports/{dbt/*,dbt_project_store,dbt_runner}.rs`, `infrastructure/postgres/{dbt_project,dbt_materialization,dbt_error}.rs`, `infrastructure/storage/dbt_project_store.rs`, `infrastructure/temporal/dbt_runner.rs`, `routes/dbt.rs`, `mcp/tools/dbt.rs` | `modules/dbt/` | `mod.rs`, `model.rs`, `repository.rs`, `project_store.rs`, `runner.rs`, `materialization.rs`, `promotion.rs`, `retention.rs`, `service.rs`, `routes.rs`, `mcp.rs` |
| `domain/query_execution/*`, `application/{query_execution,query_execution_runner,save_query_result}.rs`, `application/ports/query_execution.rs`, `infrastructure/postgres/query_execution.rs`, `routes/executions.rs` | `modules/query_execution/` | `mod.rs`, `model.rs`, `repository.rs`, `runner.rs`, `save_result.rs`, `service.rs`, `routes.rs` |
| `domain/jobs/*`, `domain/tasks/*`, `application/durable_tasks/{cancellation,reconciliation}.rs`, `application/ports/{task,task_projection}.rs`, `infrastructure/postgres/execution.rs` | `modules/jobs/` | `mod.rs`, `model.rs`, `repository.rs`, `service.rs` |

### 3. Protocol Hosts, Workflows & Entry Points

- `apps/api/src/lib.rs`: Expose `shared`, `modules`, `routes`, `mcp`, `workflows`; simplify `AppState` to hold `PgPool`, `TemporalClient`, and module services/shared managers.
- `apps/api/src/routes/mod.rs`: Merge `modules::<feature>::router()` alongside `/metrics`, CORS, `DefaultBodyLimit`, and observability middleware.
- `apps/api/src/mcp/`: Retain central `#[tool_router]` in `server.rs` (required by `rmcp`) delegating to `modules/<feature>/mcp.rs`; update `resources.rs`, `tasks.rs`, and `query.rs` to use `modules/*` and `shared/*`.
- `apps/api/src/workflows/`: Keep workflow definitions and `JobActivities` host; update `workflows/activities/*` to call `modules::<feature>::*Service`.

---

## Reference Module Layout (`workspaces`)

```rust
// apps/api/src/modules/workspaces/mod.rs
pub mod mcp;
pub mod model;
pub mod repository;
pub mod routes;
pub mod service;

pub use model::{
    slugify_workspace_name, validate_workspace_name, QueryEngine, StorageLocation, User,
    Workspace, WorkspaceDeletionInventory, WorkspaceDetails,
};
pub use repository::{PostgresWorkspaceRepository, WorkspaceRepository};
pub use routes::router;
pub use service::WorkspaceService;
```

```rust
// apps/api/src/modules/workspaces/repository.rs
use sqlx::PgPool;
use uuid::Uuid;

use super::model::{
    QueryEngine, StorageLocation, User, Workspace, WorkspaceDeletionInventory, WorkspaceDetails,
};

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait WorkspaceRepository: Send + Sync {
    async fn default_user(&self) -> Result<Option<User>, String>;
    async fn list(&self) -> Result<Vec<Workspace>, String>;
    // ...
}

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
    async fn list(&self) -> Result<Vec<Workspace>, String> {
        sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces ORDER BY created_at DESC")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }
    // ...
}
```

Where SQL columns map 1:1 to `model.rs` structs, derive `sqlx::FromRow` directly on the model types to eliminate duplicate `*Row` structs and `From<*Row>` boilerplate.

---

## Phased Migration Strategy

Each phase keeps `cargo check --all-targets` and `cargo test` green:

1. **Phase 1 — Create `src/shared/` Reusable Packages**
   - Move cross-cutting technical modules into `src/shared/`.
   - Keep temporary re-exports at legacy paths (`infrastructure::*`, `domain::data_schema`, `routes::error`) so existing code compiles continuously.
2. **Phase 2 — Migrate Leaf Feature Modules (`environments`, `workspaces`, `query_execution`)**
   - Migrate `environments` first (breaking the `workspaces` ↔ `environments` cycle), followed by `workspaces` and `query_execution`.
   - Consolidate models, co-located repository traits + Postgres impls, services, routes, and MCP tool impls into `src/modules/<feature>/`.
3. **Phase 3 — Migrate Data Pipeline Modules (`raw_assets`, `lake`, `datasets`, `dbt`)**
   - Consolidate `raw_assets` (including Kaggle & Google Drive drivers), `lake` (catalog, ingestion, outbox, refresh), `datasets` (reconciliation), and `dbt` (project store, runner, materialization, promotion, retention).
4. **Phase 4 — Consolidate `jobs/` & Composition Roots**
   - Consolidate `jobs/` (`JobManager`, task projections, cancellation, reconciliation).
   - Update `lib.rs`, `main.rs`, `bin/worker.rs`, `routes/mod.rs`, `mcp/`, and `workflows/activities/`, and remove all temporary re-exports.
5. **Phase 5 — Cleanup, Boundary Tests & Documentation**
   - Delete now-empty `src/domain/`, `src/application/`, `src/infrastructure/`, and `src/mcp/tools/` directories.
   - Rewrite `src/architecture_tests.rs` and `apps/api/tests/verify_architecture_boundaries.py` to enforce modular boundaries:
     - `src/shared/` must not import `crate::modules`, `crate::routes`, `crate::mcp`, or `crate::workflows`.
     - `src/modules/<mod_a>/` must not import private internals (`::repository::`, `::routes::`, `::mcp::`) of another `modules/<mod_b>/`; cross-module imports must use `crate::modules::<mod_b>::*` public exports.
     - `src/workflows/activities/` must delegate to module services without raw `sqlx::query*` calls.
     - Legacy DDD directories (`src/domain/`, `src/application/`, `src/infrastructure/`, `src/mcp/tools/`) must not exist.
   - Update `docs/code_organization_and_design.md`, `AGENTS.md`, and `GEMINI.md` to reflect the modular architecture.

---

## Verification Plan

### Automated Tests
Run after every phase and after final cleanup:
```bash
# 1. Verify library, API binary, worker binary, and test targets compile cleanly
cargo check --manifest-path apps/api/Cargo.toml --all-targets

# 2. Run all Rust unit tests (including preserved mockall tests) and modular boundary tests
cargo test --manifest-path apps/api/Cargo.toml

# 3. Run Python modular architecture boundary verifier
python3 apps/api/tests/verify_architecture_boundaries.py
```

When PostgreSQL, Temporal, and MinIO are running (`docker-compose up`), run the contract and integration suites:
```bash
python3 apps/api/tests/verify_dbt_api_contract.py
python3 apps/api/tests/verify_task_projection_contract.py
python3 apps/api/tests/verify_temporal_workflows.py
```

### Manual Verification
1. Start `learnsql-api` (`cargo run --manifest-path apps/api/Cargo.toml --bin learnsql-api`) and `learnsql-worker` (`cargo run --manifest-path apps/api/Cargo.toml --bin learnsql-worker`); verify migrations, bucket setup, and default workspace/environment seeding succeed.
2. Hit `GET /metrics`, `GET /api/auth/me`, and `GET /api/workspaces` to confirm HTTP routing and observability middleware.
3. Verify MCP tool listing (`tool_router_exposes_expected_tools`) and resource discovery through the RMCP endpoint.
