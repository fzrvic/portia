# Agent Instructions

## Feature Planning and Architecture

When planning a feature implementation, explicitly consider code organization and architecture. Identify clear responsibilities, module boundaries, shared abstractions, and appropriate file placement. Include the proposed file or module structure in the plan when it materially helps implementation.

Avoid placing an entire implementation in one file when it contains distinct concerns. Split code along cohesive responsibility boundaries, while avoiding unnecessary fragmentation for small or tightly coupled features.

## Testable Design

When designing or changing code, consider an object-oriented approach where it improves unit testability. Encapsulate cohesive behavior behind focused types or interfaces, keep dependencies explicit, and prefer dependency injection and composition so collaborators can be replaced with test doubles.

Apply these principles idiomatically for the implementation language—for example, use structs and traits in Rust rather than forcing class-based patterns. Avoid unnecessary abstractions when pure functions or small modules provide a simpler test seam.

When planning a code implementation, include unit tests as part of the plan. Identify the behaviors, edge cases, and failure paths to cover, along with the appropriate test file or module placement. Implement the relevant unit tests with the code unless the task explicitly excludes tests or unit testing is not technically applicable; in that case, explain why and use the closest suitable verification method.

Write API tests in Python. Place API test helpers and integration verifiers under `apps/api/tests/`, use the standard library where practical, and keep shared transport and polling behavior in focused Python modules rather than shell scripts.

## Modular Backend Architecture

Organize `apps/api` into vertical feature packages directly under `apps/api/src/` and reusable cross-cutting infrastructure/domain utility modules directly under `apps/api/src/` (such as `schema`, `storage`, `sql_engine`, and `temporal`).

Keep each feature module cohesive with clear internal files (`model.rs`, `repository.rs` or `repository/`, `service.rs`, focused capability files, plus `mod.rs` exporting the module's public API). Keep business rules and invariants in `model.rs` and `service.rs`, independent of HTTP/MCP delivery and SQL queries in persistence adapters.

Keep repository contracts feature-owned. Larger repositories use repository/ with separate contract and adapter files; small repositories may remain a single file. Direct SQL belongs in persistence adapters.

## API and MCP Consistency

When planning or implementing an API change, explicitly assess its impact on the MCP server. Include any required MCP resource, resource-template, tool, input/output schema, capability, transport, documentation, and test changes in the implementation plan.

Keep API and MCP behavior consistent where they expose the same use case, while preserving protocol-specific boundaries and error semantics. Consider backward compatibility for existing MCP clients, and document intentional differences or cases where no MCP change is required.


## Delivery adapter organization

HTTP adapters live in `apps/api/src/routes/<feature>.rs`; MCP handlers live in `apps/api/src/mcp/tools/`. Feature modules own models, repositories, services, and business helpers only. Delivery depends on feature modules; feature modules must not depend on routes or MCP.

Repository organization: lake, raw_assets, datasets, and query_execution use feature-owned repository/ directories with private contract and adapter modules and stable public re-exports. Contracts must not import SQLx or concrete infrastructure adapters.

Repository files and directories contain record persistence contracts, database adapters, row mappings, and persistence errors only. Workflow launchers, execution, importers, catalog management, artifact storage, cleanup, and provisioning belong to named feature-level capability files.

Background work is feature-owned: raw_assets owns provider imports, lake owns ingestion and change outbox persistence, datasets/materialization owns dataset propagation into query environments, materialization coordination, and applied revision state, query_execution owns query jobs and notifications. Common JobStatus lives in src/job_status.rs. jobs is retired.
