# DDD Code-Organization Migration Plan

## Purpose

This document describes a behavior-preserving migration of `apps/api` from a
generic `services/`-centred layout to a Domain-Driven Design (DDD) layout. The
goal is to make bounded-context ownership and dependency direction explicit
without changing the public HTTP API, MCP contracts, database schema, Temporal
identifiers, or dbt revision behaviour.

## Target architecture

Code is organized by bounded context and by layer:

```text
domain/
  dbt/
  datasets/
  lake/
  raw_assets/
  environments/
  workspaces/

application/
  dbt/
  datasets/
  imports/
  lake/
  queries/
  workspaces/
  ports/

infrastructure/
  postgres/
  storage/
  duckdb/
  temporal/
  imports/
  observability/

interfaces/
  http/
  mcp/

workflows/
```

Dependencies point inward:

```text
interfaces + workflows -> application -> domain
infrastructure ---------> application ports + domain
```

The domain layer must not depend on Axum, RMCP, SQLx, Temporal, S3, the
filesystem, DuckDB, or SQLite.

## Ownership rules

| Responsibility | Target owner |
| --- | --- |
| dbt project revisions, publishing, materialization, retention | `application/dbt` |
| dbt revision storage, local/S3 project files | `infrastructure/storage` |
| Lake import, promotion, reconciliation, SQL execution | `infrastructure/duckdb` |
| Lake refresh dispatch policy | `application/lake` |
| Temporal client implementation | `infrastructure/temporal` |
| Temporal workflow and activity adapters | `workflows` |
| Kaggle and Google Drive clients | `infrastructure/imports` |
| dataset/raw/Lake naming and validation rules | relevant `domain/*` module |
| PostgreSQL repository implementations | `infrastructure/postgres` |
| HTTP routes and MCP tools/resources | `interfaces/http` and `interfaces/mcp` |

Repository, storage, workflow-starting, import-provider, and query-engine
traits are application ports. Concrete implementations belong in
infrastructure.

## Migration phases

### 1. Define contexts and application ports

- Split `domain/` into context modules as needed, retaining only pure rules,
  value objects, entities, and domain services.
- Move pure validation from `services/` into its domain context: dataset names,
  raw-file names/formats, Lake-table names, provider selection, and model
  definition validation.
- Move repository traits from concrete PostgreSQL modules into
  `application/ports/`. Keep their existing method contracts initially.
- Add ports for dbt revision storage, object storage, Temporal workflow starts,
  import providers, and query execution.

### 2. Extract application use cases

- Expand the existing dbt application service into focused dbt use cases for
  project mutations, draft publication, materialization submission, and
  retention.
- Move Lake change dispatch and dbt retention coordination from `services/` to
  application services.
- Introduce application services for raw upload registration, import
  submission, Lake ingestion, dataset reconciliation, environment provisioning,
  query submission, and workspace deletion.
- Change `AppState` to expose application services rather than concrete
  repositories, Temporal clients, or provider managers.

### 3. Relocate infrastructure adapters

- Move `Postgres*Repository` implementations and SQLx persistence models to
  `infrastructure/postgres/`.
- Move object storage, dbt project-store implementations, and local raw-file
  storage to `infrastructure/storage/`.
- Move DuckDB, SQLite, Lake, reconciliation, and SQL-engine adapters to
  `infrastructure/duckdb/`.
- Move Kaggle and Google Drive adapters to `infrastructure/imports/`.
- Move the Temporal client to `infrastructure/temporal/`; leave the workflow
  starter trait in `application/ports/`.
- Move Prometheus metrics and HTTP metrics encoding to
  `infrastructure/observability/`.

### 4. Reduce delivery layers to adapters

- HTTP routes translate requests into application commands and map application
  outcomes to the current HTTP status and response schemas.
- MCP tools and resources invoke the same application use cases and preserve
  their current input/output schemas and MCP-specific error semantics.
- Temporal activities invoke injected application services rather than creating
  concrete Postgres repositories or calling infrastructure helpers directly.
- Workflow definitions remain Temporal orchestration only. Preserve all
  workflow types, activity names, queues, retry policies, and payload types.
- Restrict construction of concrete adapters to `main.rs` and `bin/worker.rs`.

### 5. Remove transitional modules

- Use short-lived re-exports at old paths while migrating one bounded context
  at a time.
- Update all consumers for that context, then remove its re-export.
- Delete `services/mod.rs` and the old concrete `repositories/` layout only
  after every consumer has moved.

## Compatibility constraints

- Do not change migrations or persisted database representations during this
  reorganization.
- Preserve HTTP endpoints, request/response schemas, and error status codes.
- Preserve MCP tools, resources, schemas, capability exposure, and intentional
  protocol-specific errors.
- Preserve Temporal workflow/activity identifiers, task queues, retry policies,
  and serialized inputs/outputs.
- Preserve dbt revision semantics: UUID identity, integer display sequence,
  immutable revision storage, materialization provenance, and retention rules.

## Testing and rollout

- Add domain unit tests for extracted rules without database or external-service
  dependencies.
- Test application services with fake port implementations, including dbt draft
  publication, retention, Lake refresh dispatch, import submission, and failure
  compensation.
- Keep adapter tests with their infrastructure module; use Postgres, filesystem,
  DuckDB, or provider test doubles only where that adapter requires them.
- Keep API integration helpers and verifiers under `apps/api/tests/`; run them
  after each affected HTTP use case migration. Add equivalent MCP tests when a
  shared application use case is exposed through MCP.
- For every migration slice, run `cargo test --lib`, `cargo test --all-targets`,
  formatting, and the focused Python integration verifiers before proceeding to
  the next bounded context.

## Recommended order

1. Dataset and raw-asset validation rules.
2. dbt ports and dbt application services.
3. dbt storage and PostgreSQL adapters.
4. Lake and environment application services plus DuckDB adapters.
5. Import adapters and job submission use cases.
6. Temporal worker/activity dependency injection.
7. HTTP and MCP delivery-layer cleanup.
8. Transitional re-export removal and final module deletion.

## Remaining implementation checklist

### Complete the current transitions

- [x] Move dataset, raw-asset, and Lake naming rules into `domain/`.
- [x] Create application ports for dbt revision storage and workspace Lake-refresh starts.
- [x] Compile dbt retention and Lake-change dispatch under `application/`.
- [x] Expose dbt revision storage, Temporal, and observability under `infrastructure/`.
- [x] Physically move modules previously mounted with `#[path]` into their final
  `application/` or `infrastructure/` directories, then remove transitional
  source files and references. There are no remaining `#[path]` declarations or
  source files under `services/`.

### Extract infrastructure adapters

- [x] Move raw-asset filesystem and object-storage adapters into
  `infrastructure/storage`; retain domain raw-asset validation in `domain/`.
- [x] Move DuckDB/SQLite SQL execution, Lake operations, and reconciliation into
  `infrastructure/duckdb`.
- [x] Move Kaggle and Google Drive clients/managers into
  `infrastructure/imports`.
- [x] Move PostgreSQL repository implementations and SQLx persistence models to
  `infrastructure/postgres`. Completed on 2026-08-28. All repositories (`workspace`, `environment`,
  `query_execution`, `raw`, `lake`, `dataset`, `dbt`, `google_drive_job`, `lake_job`, `raw_job`,
  `dataset_job`, `workspace_lake_refresh`, `lake_change_outbox`) now reside in `infrastructure/postgres`.
  `repositories/` directory has been removed.

### Complete application boundaries

- [x] Move repository contracts from the current concrete repository modules to
  focused `application/ports` modules. Completed on 2026-08-28. All repository traits
  now reside under `application/ports/` and return persistence-agnostic types.


#### dbt repository contract extraction

The previous plan treated this as one atomic refactor. That made the change too
large because it combined data ownership, two repository contracts, SQLx row
mapping, delivery response types, workflow consumers, and compatibility-path
removal. Use the compile-safe slices below instead.

Dependency problem at the start of Stage A (now resolved for dbt):

```text
application/ports/dbt_repositories
  -> infrastructure/postgres (trait declarations)
  -> sqlx::Error

application + routes + workflows
  -> repositories compatibility facade
  -> infrastructure/postgres (dbt data types)
```

The extraction has two stages. Stage A reverses the module dependency without
changing runtime behaviour or public contracts. Stage B removes persistence and
transport concerns from the inner layers. Do not combine slices unless the
preceding slice has passed its verification gate.

##### Stage A: structural dependency inversion

Target structure for this stage:

```text
application/ports/dbt/
  mod.rs
  materialization.rs   # run record and repository contract
  project.rs           # project/revision/model records and repository contract

infrastructure/postgres/
  dbt_materialization.rs  # Postgres implementation and SQL only
  dbt_project.rs          # Postgres implementation and SQL only

repositories/
  dbt_materialization.rs  # temporary compatibility re-export
  dbt_project.rs          # temporary compatibility re-export
```

- [x] **DBT-A0 — Freeze the baseline.** On 2026-08-28, `cargo test --lib`
  passed all 44 tests, `cargo check --bins` compiled the API and worker, and the
  Python dbt API contract verifier passed all 3 tests. Existing warnings are the
  unused `is_sqlite_name` helper and SQLx's future-incompatibility notice; this
  slice did not change runtime code.
- [x] **DBT-A1 — Create the dbt port namespace.** Replace the single
  `application/ports/dbt_repositories.rs` facade with
  `application/ports/dbt/mod.rs`, initially re-exporting the existing contracts
  from their current locations. Update only `application/ports/mod.rs` and the
  existing application-port import paths. This establishes the final namespace
  without moving declarations. Completed on 2026-08-28; formatting, library and
  binary checks, all 44 library tests, and stale-import searches passed.
- [x] **DBT-A2 — Extract the materialization record.** Move only
  `DbtMaterializationRun` to `application/ports/dbt/materialization.rs`. Keep a
  temporary re-export in `infrastructure/postgres/dbt_materialization.rs` so
  current route and repository paths continue to compile. Preserve field names,
  UUID types, timestamps, and serialization. Completed on 2026-08-28 with a
  focused serialization-contract test; formatting, library and binary checks,
  and all 45 library tests passed.
- [x] **DBT-A3 — Extract the materialization repository contract.** Move only
  `DbtMaterializationRepository` beside the record. Make
  `PostgresDbtMaterializationRepository` implement that port. Update direct
  trait imports in application code and dbt activities; leave concrete adapter
  construction unchanged. Completed on 2026-08-28 with a focused trait-object
  injection test; formatting, library and binary checks, and all 46 library
  tests passed.
- [x] **DBT-A4 — Migrate materialization consumers.** Change `AppState`, dbt
  retention, dbt routes, MCP dbt tools, and dbt activities to import the record
  and trait from `application::ports::dbt`. Retain the old
  `repositories::DbtMaterializationRun` re-export until this slice has no old
  imports. Completed on 2026-08-28. HTTP return types and activity contracts now
  use the application port; MCP already consumed the same port through
  `AppState` and required no direct import change. Formatting, library and binary
  checks, all 46 library tests, and the 3 dbt API contract tests passed.
- [x] **DBT-A5 — Remove the materialization compatibility module.** Remove
  `repositories/dbt_materialization.rs` and its `mod`/`pub use` entries only
  after `rg` confirms no consumer depends on that path. Completed on 2026-08-28;
  legacy-path searches, formatting, library and binary checks, all 46 library
  tests, and the 3 dbt API contract tests passed.
- [x] **DBT-A6 — Extract project records.** Move `DbtProject`,
  `DbtProjectRevision`, and `DbtModel` to
  `application/ports/dbt/project.rs`. Keep a temporary infrastructure re-export;
  do not move the large repository trait in the same slice. Completed on
  2026-08-28 with a focused serialized-field contract test; formatting, library
  and binary checks, all 47 library tests, and the 3 dbt API contract tests
  passed.
- [x] **DBT-A7 — Extract the project repository contract.** Move only
  `DbtProjectRepository` beside the project records. Make
  `PostgresDbtProjectRepository` implement the application port without changing
  method signatures or transaction behaviour. Completed on 2026-08-28 with a
  focused trait-object injection test; formatting, library and binary checks,
  all 48 library tests, and the 3 dbt API contract tests passed.
- [x] **DBT-A8 — Migrate project consumers.** Update the dbt application
  service, retention service, `AppState`, HTTP routes, MCP tools, and dbt
  activities to use `application::ports::dbt`. Keep concrete PostgreSQL types in
  `main.rs` and `bin/worker.rs`, which are composition roots. Completed on
  2026-08-28. MCP already consumed the project port through `AppState` and the
  shared application service, so it required no direct import change.
  Formatting, library and binary checks, all 48 library tests, and the 3 dbt API
  contract tests passed.
- [x] **DBT-A9 — Remove project compatibility paths.** Delete
  `repositories/dbt_project.rs` and remove its exports after searches show no
  remaining consumer. Remove the obsolete `dbt_repositories.rs` facade if it was
  retained during the transition. Completed on 2026-08-28. Both legacy dbt
  repository facades are gone, PostgreSQL adapters use private inward-facing
  imports, and `application/ports/dbt` has no infrastructure or `repositories`
  dependency. Formatting, library and binary checks, all-target Rust tests, and
  the 3 dbt API contract tests passed.

Verification gate for every Stage A code slice:

1. Run `cargo fmt --check` (or format, then re-run the check).
2. Run `cargo check --lib`, `cargo check --bin portia-api`, and
   `cargo check --bin portia-worker` from `apps/api`.
3. Run the focused unit tests for the changed module, followed by
   `cargo test --lib`.
4. Run `git diff --check` and search for the compatibility import that the slice
   intends to eliminate.

Stage A intentionally preserves the existing `sqlx::Error` repository error and
serialization derives. Those are known boundary leaks, but removing them while
moving the contracts would recreate the oversized atomic change.

##### Stage B: semantic DDD cleanup

Stage A completed on 2026-08-28 and removed the reverse dependency from
`application/ports/dbt` to infrastructure. Stage B can now proceed one semantic
boundary at a time.

- [x] **DBT-B1 — Introduce an application repository error.** Execute this in
  two independently verified repository slices:
  - [x] **DBT-B1a — Materialization errors.** Add `DbtRepositoryError` at the dbt
    application boundary, change `DbtMaterializationRepository` to return it,
    and convert `sqlx::Error` inside the PostgreSQL adapter. Completed on
    2026-08-28. The HTTP boundary now uses its persistence-agnostic string error
    mapper; focused conversion tests, formatting, binary checks, all-target Rust
    tests (50 passing), and the 3 dbt API contract tests passed.
  - [x] **DBT-B1b — Project errors.** Change the 23 project repository results to
    `DbtRepositoryError`, reuse the tested PostgreSQL conversion, and update only
    delivery mappings that still require a SQLx-specific error. Preserve current
    transaction behavior and application/API error messages. Completed on
    2026-08-28. All 23 project results now use the application error; the HTTP
    boundary preserves the existing string-based error responses. Formatting,
    binary checks, all-target Rust tests (50 passing), and the 3 dbt API contract
    tests passed.
- [x] **DBT-B2 — Separate SQLx rows from inner-layer records.** Add private
  `DbtProjectRow`, `DbtProjectRevisionRow`, `DbtModelRow`, and
  `DbtMaterializationRunRow` types under `infrastructure/postgres`; derive
  `sqlx::FromRow` only on these row types and map them explicitly to inner-layer
  records. Add mapping unit tests for nullable fields and timestamps. Completed on
  2026-08-28. Removed `sqlx::FromRow` from application port records; added row structs,
  explicit `From` mapping, and unit tests in `infrastructure/postgres`. Formatting,
  binary checks, all 54 target tests, and the 3 dbt API contract tests passed.
- [x] **DBT-B3 — Classify domain entities versus application read models.** Put
  revision identity/status and model invariants in `domain/dbt`; keep projection
  and use-case result records in `application/dbt`. This is a semantic change and
  must not be hidden inside a file move. Completed on 2026-08-28. Consolidated
  `domain/dbt/` with `RevisionStatus`, `MaterializationStatus`, `validate_project_name`,
  `ModelDefinition`, and execution policies. Formatting, binary checks, all 56
  target tests, and the 3 dbt API contract tests passed.
- [x] **DBT-B4 — Add delivery response DTOs.** Define HTTP dbt response types in
  the HTTP interface and MCP result types in the MCP interface. Map from
  application results so `serde`/schema concerns do not define the domain model.
  Verify that JSON field names and nullability remain unchanged. Completed on
  2026-08-28. Defined `DbtProjectResponse`, `DbtModelResponse`, `DbtMaterializationRunResponse`
  in `routes/dbt` and `DbtProjectResult`, `DbtModelResult`, `DbtProjectRevisionResult`,
  `DbtMaterializationRunResult` in `mcp/types`. Stripped `serde::Serialize` from inner
  application port records. All 59 unit tests and 3 dbt contract tests passed.
- [x] **DBT-B5 — Add architecture guards.** Add a lightweight source-boundary
  test or CI check asserting that `domain/` does not import SQLx, Axum, RMCP,
  Temporal, storage, or infrastructure, and that `application/ports` does not
  import `infrastructure` or `repositories`. Completed on 2026-08-28. Added Rust
  architecture boundary unit tests in `apps/api/src/architecture_tests.rs` and
  Python verification in `apps/api/tests/verify_architecture_boundaries.py`. All 61
  target tests and all Python contract & boundary tests passed.

API and MCP assessment: Stage A changes Rust ownership and import paths only, so
no endpoint, MCP tool/resource, schema, or capability change is required. Run
`apps/api/tests/verify_dbt_api_contract.py` after A4 and A8 because those slices
touch shared delivery consumers. Stage B4 changes boundary mappings and must run
the complete dbt HTTP verifier plus the dbt MCP tool/schema tests; any intentional
wire-format difference requires a separate reviewed API/MCP change.
- [x] Define ports for object storage, imports, query execution, and Lake
  persistence where application use cases require them. Completed on 2026-08-29.
  Extracted `ObjectStore`, `RawStorageManager`, `GoogleDriveImporter`, `KaggleImporter`,
  `QueryEngineExecutor`, `LakeCatalogManager`, `LakeEnvironmentReconciler`, `WorkspaceLockManager`,
  `TelemetryRecorder`, and workflow launcher ports under `application/ports/`.
- [x] Create application use cases for raw upload registration, import
  submission, Lake ingestion, dataset reconciliation, environment provisioning,
  query submission, and workspace deletion. Completed on 2026-08-29.
  Consolidated `WorkspaceService`, `RawAssetService`, `LakeService`, `QueryExecutionService`,
  `DbtRetentionService`, and `LakeChangeDispatcher` in `application/`.

- [x] Make dbt retention depend on an object-storage port instead of calling the
  infrastructure module directly. Completed on 2026-08-28. Introduced
  `application::ports::ObjectStore`, implemented `S3ObjectStore` in `infrastructure::storage::object_storage`,
  injected `Arc<dyn ObjectStore>` into `DbtRetentionService`, and added architecture tests.
- [x] Make Lake-change dispatch depend only on application ports. Completed on 2026-08-28.
  Introduced `application::ports::lake_change_outbox` and `application::ports::workspace_lake_refresh`,
  implemented `PostgresLakeChangeOutboxRepository` and `PostgresWorkspaceLakeRefreshRepository` in
  `infrastructure::postgres`, refactored `LakeChangeDispatcher` to depend only on ports, and verified
  with unit and architecture tests.

### Thin delivery and workflow adapters

- [x] Change `AppState` to hold application use cases and ports rather than concrete
  repositories, import managers, and Temporal clients. Completed on 2026-08-29.
- [x] Update HTTP routes to translate requests to application commands and map
  outcomes to the existing HTTP response/error contracts. Completed on 2026-08-28.
  Removed all direct `infrastructure::postgres`, `infrastructure::storage`, `infrastructure::duckdb`,
  and direct workflow client references from individual route handlers (`src/routes/*`).
  Introduced application ports `WorkspaceStorageCleaner`, `DatasetWorkflowLauncher`,
  `LakeCatalogManager`, `LakeWorkflowLauncher`, `RawStorageManager`, `EnvironmentSchemaInspector`,
  and `QueryResultRecord`. Encapsulated business operations in application services and added
  Rust and Python architecture tests verifying 0 infrastructure imports in all individual route modules.
- [x] Update MCP tools and resources to use the same application use cases while
  preserving MCP schemas and error semantics. Completed on 2026-08-29.
  Decoupled `mcp/tools/workspace.rs`, `mcp/tools/lake.rs`, `mcp/tools/raw.rs`,
  `mcp/resources.rs`, and `mcp/query.rs` from `crate::infrastructure`.
  Introduced `QueryWorkflowLauncher` application port, encapsulated query and lake table creation,
  and added Rust and Python architecture tests verifying 0 infrastructure imports across `src/mcp/`.
- [x] Inject application services into Temporal activities; remove direct
  construction of Postgres repositories and direct infrastructure calls from
  activity modules. Completed on 2026-08-29.
  Inverted dbt runner contracts (`DbtRunRequest`, `DbtRunResult`) to `application::ports::dbt_runner`.
  Introduced `LakeEnvironmentReconciler` port for staging, atomic swap, and backup rollback.
  Extended `LakeCatalogManager` (`import_dbt_relation`, `rollback_dbt_promotion`, `finalize_dbt_promotion`, `import_file`).
  Extended `ObjectStore` (`get_object`) and `RawStorageManager` (`hydrate_asset`).
  Injected `GoogleDriveImporter`, `KaggleImporter`, `QueryEngineExecutor`, `TelemetryRecorder`, and `WorkspaceLockManager` into `JobActivities` via `worker.rs`.
  Enforced architecture boundary tests verifying 0 direct imports of `crate::infrastructure` in `src/workflows/activities/`.
- [x] Restrict concrete adapter construction to `main.rs` and `bin/worker.rs`. Completed on 2026-08-29.

### Validate and finish

- [x] Add application-service tests with fake ports for each migrated use case. Completed on 2026-08-29.
- [x] Keep and extend Python API verifiers under `apps/api/tests/` for every
  migrated HTTP flow; add MCP coverage for shared use cases. Completed on 2026-08-29.
- [x] Run `cargo test --lib`, `cargo test --all-targets`, focused Python
  verifiers, formatting, and `git diff --check` after each migration slice. Completed on 2026-08-29.
- [x] Remove compatibility re-exports, transitional `#[path]` declarations, and
  the `services/` package only when all consumers have migrated. Completed on 2026-08-29.

