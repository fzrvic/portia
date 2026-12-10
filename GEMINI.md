# Antigravity Agent Instructions

Welcome to the **Portia** (Mini Personal Data Warehouse) monorepo (`portia`). This document defines the architectural guidelines, design standards, and development protocols for AI coding agents operating in this codebase.

---

## 1. Feature Planning and Architecture

- **Structured Planning**: When planning a feature implementation, explicitly define code organization and architecture. Identify clear responsibilities, module boundaries, shared abstractions, and appropriate file placement. Include the proposed file or module structure in the plan when it materially helps implementation.
- **Cohesive Modularity**: Avoid placing an entire implementation in a single file when it contains distinct concerns. Split code along cohesive responsibility boundaries, while avoiding unnecessary fragmentation for small or tightly coupled features.
- **Project Structure**:
  - `apps/api`: Modular Rust backend web service (Axum, SQLx, Tokio, MCP server).
  - `apps/web`: Web frontend application.
  - `docs/`: System documentation, API specifications, and architectural references.

---

## 2. Testable Design & Unit Testing

- **Idiomatic Decoupling**: Encapsulate cohesive behavior behind focused types or interfaces. Prefer dependency injection and composition so collaborators can be replaced with test doubles.
- **Idiomatic Rust**: Apply testable design idiomatically for Rust—use structs and traits rather than forcing class-based patterns. Avoid unnecessary abstractions when pure functions or small modules provide a simpler test seam.
- **Test Planning & Implementation**: Always include unit tests as part of any feature plan. Identify behaviors, edge cases, and failure paths to cover, along with appropriate test file/module placement. Implement the relevant unit tests with the code unless explicitly excluded or technically inapplicable.

---

## 3. Modular Backend Architecture (`apps/api`)

- **Feature Modules (`apps/api/src/`)**: Organize backend capabilities into vertical feature modules (`workspaces`, `environments`, `query_execution`, `raw_assets`, `lake`, `datasets`, `dbt`). Each module encapsulates its own `model.rs`, `repository.rs` or `repository/`, `service.rs`, and focused capability files, with `mod.rs` exposing its public API.
- **Reusable Modules (`apps/api/src/`)**: Place reusable cross-cutting utilities and drivers directly under `src/` (`error`, `job_status`, `observability`, `schema`, `sql_engine`, `storage`, `temporal`, `workload`).
- **Concern Separation**: Keep domain rules and invariants in `model.rs` and `service.rs`, independent of HTTP/MCP delivery (`routes.rs`, `mcp.rs`) and SQL persistence (`repository.rs`).

---

## 4. Architectural & Database Rules (Repository Pattern)

- **Strict Repository Pattern**: Direct database queries (`sqlx::query*`) inside `routes.rs`, `mcp.rs`, `service.rs`, `apps/api/src/routes/`, `apps/api/src/mcp/`, or workflow activities are strictly prohibited.
- **Contract & Implementation**:
  1. Co-locate the repository trait (e.g. `WorkspaceRepository` with `#[cfg_attr(test, mockall::automock)]`) and its concrete `Postgres*Repository` implementation in the owning module's `repository.rs`.
  2. Register and inject the repository via `AppState` as `Arc<dyn EntityRepository>` in `apps/api/src/lib.rs` and `apps/api/src/main.rs`.
- **Reference Documentation**: Refer to `docs/code_organization_and_design.md` for architectural details and implementation patterns.

---

## 5. API and MCP Consistency

- **MCP Impact Assessment**: When planning or implementing an API change, explicitly assess its impact on the MCP server (`apps/api/src/mcp/`). Include any required MCP resource, resource-template, tool, input/output schema, capability, transport, documentation, and test changes in the implementation plan.
- **Consistent Semantics**: Keep API and MCP behavior consistent where they expose the same use case, while preserving protocol-specific boundaries and error semantics.
- **Backward Compatibility**: Preserve backward compatibility for existing MCP clients, and document intentional differences or cases where no MCP change is required.

---

## 6. Monorepo Commands & Tooling Reference

- **Backend (API)**:
  - Run dev: `npm run dev:api` (or `cargo run` in `apps/api`)
  - Build release: `npm run build:api` (or `cargo build --release` in `apps/api`)
  - Run tests: `cargo test` in `apps/api`
- **Frontend (Web)**:
  - Run dev: `npm run dev:web`
  - Build: `npm run build:web`
- **Database (Docker)**:
  - Start PostgreSQL: `npm run db:up`
  - Stop PostgreSQL: `npm run db:down`


## Delivery adapter organization

HTTP adapters live in `apps/api/src/routes/<feature>.rs`; MCP handlers live in `apps/api/src/mcp/tools/`. Feature modules own models, repositories, services, and business helpers only. This supersedes earlier instructions to co-locate routes.rs and mcp.rs inside feature modules. Delivery depends on feature modules; feature modules must not depend on routes or MCP.

Repository organization: lake, raw_assets, datasets, and query_execution use feature-owned repository/ directories with private contract and adapter modules and stable public re-exports. Contracts must not import SQLx or concrete infrastructure adapters.

Repository files and directories contain record persistence contracts, database adapters, row mappings, and persistence errors only. Workflow launchers, execution, importers, catalog management, artifact storage, cleanup, and provisioning belong to named feature-level capability files.

Background work is feature-owned: raw_assets owns provider imports, lake owns ingestion and change outbox persistence, datasets/materialization owns dataset propagation into query environments, materialization coordination, and applied revision state, query_execution owns query jobs and notifications. Common JobStatus lives in src/job_status.rs. jobs is retired.
