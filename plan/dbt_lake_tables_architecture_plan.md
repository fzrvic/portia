# dbt-backed Lake Tables: Backend Architecture Plan

## Status and scope

**Status:** implementation in progress.

## Implementation progress

Completed:

- Stage 1 dbt project/model CRUD, immutable revisions, local/S3 project-store adapters, REST, and MCP tools/resources.
- Stage 2 dedicated Python Temporal dbt activity worker with a typed Rust/Python execution contract, heartbeats, input validation, timeouts, cancellation cleanup, error redaction, and Docker isolation.
- Stage 3 materialization runs, DuckDB-to-DuckLake promotion, Parquet output, Lake origins, and REST/MCP run status.
- Stage 4 core implementation: transactional Lake-change outbox, coalesced workspace refreshes, rollback/locking, durable revision tracking, and dataset membership routing through the same refresh path.

Remaining:

- A production-deployment retention-lifecycle exercise covering the seven-day
  expiry boundary.
- Temporal queue/worker and container resource telemetry, and a
  distinct-workspace one-versus-two-replica
  benchmark before horizontal runner scaling. The current decision is to
  retain one runner replica; see the
  [scaling evaluation](../docs/dbt_runner_scaling.md) and
  [observability plan](service_observability_metrics_plan.md).

Completed Stage 5 capabilities include controlled tests, source declarations,
upstream graph selection, narrow incremental materialization, pinned approved
packages, and seven-day artifact/revision retention. The runner uses only the
approved package namespaces (`dbt_utils`, `audit_helper`, `codegen`,
`dbt_external_tables`, `dbt_expectations`, and `dbt_project_evaluator`) from
its image-owned offline bundle; see the [vendoring contract](../docs/dbt_vendored_packages.md).
Workspace refreshes now rebuild only datasets that reference a retained,
changed Lake table; deletion, membership, and unknown event types retain the
safe full-workspace path.

## Adopted Stage 5 policies

- **Project storage:** use immutable revision prefixes through `DbtProjectStore`: S3-compatible object storage in production and local storage in development/tests. Git storage is not supported.
- **dbt capabilities:** permit controlled macros and packages only through an explicit server-side allowlist. Arbitrary package installation, hooks, and network access remain disabled.
- **Retention:** retain dbt project revisions, run artifacts, and logs for seven days. Canonical DuckLake data follows Lake-table lifecycle and is not removed by artifact cleanup.
- **Limits:** enforce one active materialization per workspace. The current 25-minute runner timeout is the default runtime limit. Storage is not quota-limited initially.
- **Runner resources:** the dbt runner is capped to one CPU and 2 GiB of physical memory by default. Its dbt child has a separate 4 GiB virtual-address-space cap, which accommodates normal Python/DuckDB mappings while the container cgroup enforces actual memory consumption. Deployments may tune `DBT_RUNNER_CPU_LIMIT`, `DBT_RUNNER_MEMORY_LIMIT`, and `DBT_RUN_MEMORY_LIMIT_MB` within the validated bounds.

LearnSQL will support two explicit ways to create a Lake table:

1. **Direct ingestion** — the existing raw-file import and saved-query paths.
2. **dbt materialization** — a versioned dbt model is run with DuckDB, and its result becomes a managed Lake table.

Both paths must converge on the same Lake table contract: a stable Lake table identity, schema, row count, status, lineage, and DuckLake-managed Parquet data. Dataset membership continues to refer only to Lake tables; it does not need to know which producer created one.

The first deliverable is dbt model CRUD and durable model storage. Materialization, Lake integration, and automatic dataset refresh follow in separate stages.

## Current-state findings

The Rust API already has the foundations needed for the feature:

- `services/lake.rs` attaches a workspace-scoped DuckLake catalog and stores lake data in local storage or S3-compatible object storage.
- Raw-file ingestion creates DuckLake tables through a Temporal workflow. Saving a completed query exports Parquet before registering a Lake table.
- `lake_tables` currently requires `raw_file_id`, so it cannot represent a dbt-produced table without a schema migration.
- Dataset reconciliation rebuilds every DuckDB or SQLite environment from a dataset's Lake-table memberships. It currently runs only when a dataset changes (and when a saved query is attached to a dataset), not when an existing Lake table's contents change.
- Object storage has S3 directory upload/download helpers, but not a domain-level versioned file-store interface.
- API routes and MCP tools expose equivalent Lake and Dataset operations. Any new model-management use case must be designed for both surfaces.

## Architecture decision

### Bounded contexts and ownership

| Bounded context | Owns | Does not own |
| --- | --- | --- |
| **Transformation** | dbt projects, model definitions, revisions, run requests, dbt artifacts, model lineage | Lake catalog metadata and dataset membership |
| **Lake** | Canonical Lake-table identity, producer lineage, schema, status, and DuckLake materialization | dbt source files or dbt execution details |
| **Dataset** | Dataset-to-Lake-table membership and environment refresh requests | How a Lake table was produced |
| **Storage** | Versioned project files and run artifacts through a storage-port abstraction | Domain authorization, dbt parsing, or Lake-table registration |
| **Environment** | DuckDB/SQLite read environments built from a consistent dataset snapshot | dbt project execution |

Dependency direction is inward: Axum and MCP adapters call application services; application services depend on domain ports; PostgreSQL, S3, local disk, DuckDB, dbt, and Temporal implement those ports. No route, MCP handler, or workflow activity should contain direct SQLx queries for these new concepts.

### Recommended execution topology

Keep the public API and orchestration in Rust. Use a **separate Python dbt
Temporal activity worker** for dbt invocation, but do not create a second
user-facing Python backend.

The Rust worker starts a durable Temporal `DbtMaterializationWorkflow`. It
prepares the durable run in Rust, schedules a narrow `run(request) -> result`
activity on the dedicated Python `learnsql-dbt-runner` task queue, then promotes
the artifact in Rust. The Python worker has pinned `dbt-core` and `dbt-duckdb`.
The runner:

1. receives a revision identifier and a restricted execution request;
2. hydrates the revision into an isolated local working directory;
3. generates a `profiles.yml` pointing only to the staged DuckDB database;
4. runs a single selected model with packages, macros, and network access controlled by policy;
5. returns structured dbt artifacts (`manifest.json`, `run_results.json`, logs) and the materialized model relation; and
6. removes the worktree on success, failure, or cancellation.

The Rust Lake service opens the staged DuckDB database, exports the selected relation as Parquet, and imports that Parquet into the workspace DuckLake catalog. DuckLake remains the writer of the canonical Lake-table Parquet files.

### Why a Python runner is recommended

| Option | Assessment | Decision |
| --- | --- | --- |
| Run dbt CLI from the Rust Temporal worker | Fastest proof of concept, but couples Python environments, dbt adapter upgrades, process cancellation, and structured artifacts to the Rust image. | Do not use as the production architecture. It may be a local-development spike only. |
| Embed Python in the Rust process | Adds interpreter lifecycle, packaging, GIL, and crash-isolation complexity without simplifying dbt ownership. | Reject. |
| Separate Python dbt runner with a narrow internal API/activity contract | Matches dbt's native ecosystem, pins Python dependencies independently, isolates untrusted SQL/macros, and lets Rust keep API, authorization, jobs, and Lake ownership. | **Adopt.** |
| Reimplement dbt compilation in Rust | Would require reproducing dbt's Jinja, macro, adapter, artifact, and dependency semantics. | Reject. |

The runner is a Temporal activity worker, not publicly reachable. It uses
Temporal's durable queue rather than an HTTP service or a custom message broker,
with a shared S3-backed artifact location.

## Storage design

### Do not use S3 as a mounted filesystem

Avoid FUSE or a POSIX filesystem shim on top of S3. Object stores do not provide reliable POSIX rename, locking, directory semantics, or low-latency metadata operations that dbt expects. Instead, define a file-store port and stage local worktrees for each run.

```text
DbtProjectStore (domain port)
  ├── S3DbtProjectStore       production default; immutable revision prefixes
  ├── LocalDbtProjectStore    development and unit/integration tests

DbtWorktreeManager (application/infrastructure port)
  └── hydrates one immutable revision into a temporary local directory for dbt
```

Required `DbtProjectStore` operations:

- create a project and its initial revision;
- write, read, list, and delete model files within a revision draft;
- atomically publish a revision after validation;
- fetch an immutable revision into a local worktree;
- store and retrieve run artifacts; and
- delete a project and its objects after its database record is removed.

S3 key layout (internal, not an API contract):

```text
dbt/projects/{workspace_id}/{project_id}/revisions/{revision_id}/
  dbt_project.yml
  models/{model_path}.sql
  macros/...                 # deferred beyond the first release
  packages.yml               # deferred beyond the first release

dbt/runs/{workspace_id}/{run_id}/
  manifest.json
  run_results.json
  logs.txt
  output/{model_id}.parquet  # temporary/intermediate, not canonical Lake data
```

Use immutable published revisions. Updates create a draft revision, validate it, then publish it. A materialization always records the exact immutable revision it ran. This enables retry and audit without mutable-source races.

## Domain model and schema changes

### New aggregates

`DbtProject`

- workspace-scoped project metadata and storage location;
- default execution policy (DuckDB only in the first release);
- current published revision.

`DbtModel`

- project-scoped logical model identity;
- path, dbt model name/alias, enabled state, optional description, and current source revision;
- not a Lake table by itself.

`DbtMaterializationRun`

- immutable run request, selected model, selected project revision, status, timestamps, error, dbt artifact locations, output schema and row count;
- idempotency key/workflow ID so Temporal retries cannot publish duplicate output.

`LakeTableOrigin`

- producer type (`RAW_FILE`, `QUERY`, `DBT_MODEL`), producer ID, producer revision/run ID, and optional source relation;
- enforces exactly one origin for a Lake table.

### Migration strategy

Do not overload `raw_file_id` with synthetic dbt files. Migrate Lake lineage in a backward-compatible sequence:

1. add nullable `lake_tables.raw_file_id` (or introduce `lake_table_origins` first and retain the old column during migration);
2. backfill existing Lake tables with `RAW_FILE` origins; backfill saved-query tables with `QUERY` origins where their raw asset metadata identifies the query;
3. add `producer_type`, `producer_id`, `producer_revision_id`, and `last_materialization_id` via a normalized `lake_table_origins` table; and
4. after all existing reads use origins, remove the direct raw-file assumption from `LakeTable` and its repository contract.

New tables should include `dbt_projects`, `dbt_project_revisions`, `dbt_models`, `dbt_materialization_runs`, and `lake_table_origins`. Add unique constraints for workspace/project/model names, published revision identity, one origin per Lake table, and one active materialization per model. Store dbt JSON artifacts in S3; PostgreSQL stores stable identifiers, summaries, and error metadata only.

## Materialization and refresh flows

### dbt model materialization

```text
create/update model → publish revision → request materialization
  → Temporal DbtMaterializationWorkflow
  → Python `learnsql-dbt-runner` Temporal activity creates staged DuckDB relation
  → Rust Lake materializer COPYs relation to staged Parquet
  → DuckDB imports Parquet into DuckLake as the canonical Lake table
  → atomically register/update LakeTable + DBT_MODEL origin
  → publish LakeTableChanged event
  → coalesced DatasetRefreshWorkflow rebuilds affected environments
```

First-release guardrails:

- support SQL models materialized as a table only;
- one selected dbt model maps to one configured Lake-table name;
- inputs are read from the workspace's DuckLake catalog, exposed to dbt through a staged DuckDB database or controlled views;
- disable packages, arbitrary macros, Python models, seeds, snapshots, hooks, and external network access until each has an explicit security model;
- validate model path and name, restrict model SQL to a project workspace, apply time/memory/disk limits, and redact credentials from logs; and
- write to a temporary Lake table/version and atomically promote only after schema inspection and metadata registration succeed.

Later stages may add model DAG selection, macros, packages with allowlists, source declarations, tests, and incremental materializations. They must not change the canonical Lake-table contract.

### Unified Lake-table change event

Every successful Lake mutation—raw import, saved-query creation, dbt materialization, replacement, or deletion—must publish a durable `LakeTableChanged` domain event inside the same PostgreSQL transaction as its metadata change. Use an outbox table and dispatcher rather than in-process callbacks, so crashes and Temporal retries cannot lose refreshes.

The event includes workspace ID, Lake table ID, change type, origin, version/run ID, and a monotonically increasing workspace Lake revision. The dispatcher coalesces events by workspace and starts one idempotent refresh workflow.

### Dataset environment refresh

`DatasetRefreshWorkflow` replaces the current reconciliation-only trigger:

1. acquire the existing workspace advisory lock;
2. read a consistent dataset membership and Lake revision snapshot;
3. determine datasets referencing changed Lake tables (or all workspace datasets for the first release);
4. stage replacement DuckDB and SQLite database files using the existing reconciliation builder;
5. atomically swap staged files and persist the applied Lake revision per environment; and
6. acknowledge the outbox event only after all affected environments are on the requested revision.

Dataset create/update/delete should enqueue this same refresh use case rather than duplicate environment-rebuild logic. A model change that fails must leave the prior canonical Lake table and environments available; its run is marked failed and emits no `LakeTableChanged` event.

## API and MCP plan

### REST API (new)

Add workspace-scoped routes, with durable materialization jobs returning `202 Accepted`:

- `POST /api/workspaces/:workspace_id/dbt/projects`
- `GET /api/workspaces/:workspace_id/dbt/projects`
- `GET|PATCH|DELETE /api/workspaces/:workspace_id/dbt/projects/:project_id`
- `POST /api/workspaces/:workspace_id/dbt/projects/:project_id/models`
- `GET /api/workspaces/:workspace_id/dbt/projects/:project_id/models`
- `GET|PATCH|DELETE /api/workspaces/:workspace_id/dbt/projects/:project_id/models/:model_id`
- `POST /api/workspaces/:workspace_id/dbt/models/:model_id/materializations`
- `GET /api/workspaces/:workspace_id/dbt/materializations/:run_id`

Model deletion rejects deletion while a materialization is running. The first-release policy is to **retain the last successfully materialized Lake table** until a separate explicit Lake-table deletion, preserving existing dataset availability. Use exact-name confirmation for destructive MCP operations, matching existing conventions.

### MCP surface (new)

Expose matching tools and resources once REST CRUD is stable:

- resources: projects, models, model revisions, materialization runs, and Lake-table origin metadata;
- tools: create/update/delete dbt project, create/update/delete dbt model, start materialization, and get run status;
- tool schemas: model path/name, SQL definition, materialization target, and optional project/revision selection;
- update the MCP tool-router contract test to enumerate the new tools; and
- preserve existing Lake-table and dataset tools unchanged, while returning origin metadata in Lake resources where backward compatible.

Every REST contract change must include the corresponding MCP impact assessment, schema update, documentation, and compatibility test under the repository's API/MCP consistency rule.

## Proposed file and module structure

```text
apps/api/src/
  domain/
    transformation/          # DbtProject, DbtModel, revision/run state, invariants
    lake/                    # LakeTable origin and LakeTableChanged event
    dataset/                 # dataset refresh intent and revision rules
  application/
    transformation/          # CRUD and materialization use cases
    lake/                    # canonical Lake promotion use case
    dataset/                 # coalesced environment refresh use case
  repositories/
    dbt_project.rs
    dbt_model.rs
    dbt_materialization.rs
    lake_origin.rs
    lake_change_outbox.rs
  services/
    project_store/           # port + S3/local implementations
    dbt_runner.rs            # Rust/Python Temporal execution contract
    lake_materializer.rs
    dataset_refresh.rs
  workflows/
    dbt_materialization.rs
    dataset_refresh.rs
  routes/
    dbt.rs
  mcp/
    tools/dbt.rs
    resources.rs             # extend with dbt resources
    types.rs                 # dbt tool inputs

apps/dbt-runner/
  Dockerfile
  pyproject.toml
  app.py                     # isolated dbt execution implementation
  temporal_worker.py         # named Python Temporal activity worker
  tests/
```

The exact Rust `domain/` and `application/` module introduction should be done as an incremental refactor, beginning with new dbt code. Existing Lake and Dataset code can be moved behind ports as it is touched; do not block the first dbt stage on a wholesale rewrite. However, the new code must not add more direct SQLx access to route handlers or workflow activities.

## Development stages

### Stage 0 — Foundations and contracts

- Approve the Lake-table origin migration approach and the output-deletion policy.
- Define domain types, repository traits, error taxonomy, runner protocol, storage-port contract, and outbox event schema.
- Add migrations for dbt metadata, Lake origins, outbox events, and environment-applied revision tracking. Backfill existing origins.
- Introduce repository implementations and inject traits into `AppState`/worker dependencies.
- Add architecture decision records for the Python runner and storage abstraction.

**Unit tests:** domain state transitions, path/name validation, origin exclusivity, event payload construction, and repository mock-driven application-service tests. **Integration tests:** migration/backfill and PostgreSQL constraints.

### Stage 1 — Versioned project storage and dbt model CRUD

- Implement `DbtProjectStore` with local and S3 implementations; use S3 in Docker Compose.
- Add project/revision/model repositories and application services.
- Implement REST CRUD, model revision publishing, validation, authorization, and destructive-operation rules.
- Add matching MCP resources/tools after REST contracts are stable.
- Do not execute dbt yet; expose a clear `NOT_MATERIALIZED` model state.

**Unit tests:** S3/local store contract suite, atomic publish, path traversal prevention, concurrent revision conflict, CRUD validation, API/MCP schema parity. **Integration tests:** MinIO/RustFS-compatible S3 round-trip and API/MCP authorization.

### Stage 2 — Python runner proof of integration

- Build the pinned `apps/dbt-runner` image with `dbt-core` and `dbt-duckdb`.
- Implement the internal runner contract, isolated worktree hydration, profiles generation, cancellation, resource limits, structured artifacts, and log redaction.
- Add a Temporal `DbtMaterializationWorkflow` that performs Rust prepare,
  named Python execution on `learnsql-dbt-runner`, and Rust Lake promotion.
- Validate the typed JSON request/result contract through the cross-language
  Temporal activity; use activity heartbeats and cancellation rather than an
  HTTP health or protocol endpoint.

**Unit tests:** runner request validation, profile generation, artifact parsing, cancellation cleanup, and malicious-path rejection. **Integration tests:** a known model executes in DuckDB and produces the expected relation/artifacts.

### Stage 3 — Promote dbt output into Lake tables

- Implement `LakeMaterializer`: export the staged DuckDB relation to temporary Parquet, create/replace the canonical DuckLake table, inspect schema/row count, and atomically record a `DBT_MODEL` origin.
- Add materialization run APIs, status resources, REST endpoint, and MCP tool.
- Implement replacement/version semantics and failure rollback so a failed run does not corrupt the prior Lake table.
- Extend Lake APIs/resources with backward-compatible origin information.

**Unit tests:** name mapping, promotion state machine, idempotency, rollback, and Lake-origin invariants. **Integration tests:** dbt model → Parquet → DuckLake table, queryable through both current DuckDB and SQLite environments.

### Stage 4 — Unified Lake-change refresh

- Implement transactional outbox publication for all Lake mutation paths, including existing raw imports, query-derived tables, dbt materializations, and deletions.
- Replace duplicated dataset-reconciliation triggering with `DatasetRefreshWorkflow` and coalescing by workspace Lake revision.
- Track applied revisions per environment and make retries safe across file swaps and metadata commits.
- Add observability: run IDs, Lake revision, affected datasets/environments, durations, retries, and failure reason.

**Unit tests:** coalescing, affected-dataset selection, idempotency, no-op refresh, and retry/rollback decisions. **Integration tests:** update a dbt model, materialize, and verify every affected DuckDB/SQLite environment reflects the new table while unaffected datasets do not rebuild.

### Stage 5 — Hardening and expanded dbt capability

- Add dbt tests, source declarations, dependency-aware selection, incremental models, and controlled macros/packages only after the core model path is reliable.
- Add quotas, runner concurrency controls, audit retention, artifact lifecycle cleanup, and disaster-recovery drills.
- The worker runs artifact/revision cleanup daily. Database metadata remains as a lightweight audit record with artifact locations cleared only after storage deletion succeeds; current project revisions and canonical Lake tables are excluded. Superseded published revisions and abandoned drafts follow the same seven-day payload-retention policy.
- The operational [recovery drill](../docs/dbt_lake_disaster_recovery.md) covers S3 revision/artifact recovery, the DuckLake catalog/data pair, PostgreSQL outbox replay, cancellation rollback, and seven-day retention verification.
- Evaluate horizontal runner scaling and external session/object-store hardening based on measured workloads.

**Tests:** compatibility matrix across pinned dbt/DuckDB versions, storage-provider conformance suite, migration/recovery tests, and load/cancellation tests.

## Acceptance criteria for the first end-to-end release

1. A user can create, update, list, and delete a workspace-scoped dbt SQL model through REST and MCP.
2. Definitions are stored as immutable revisions in S3 and can be hydrated using the same storage-port contract in local tests.
3. A selected model can run with DuckDB and produce a canonical DuckLake-backed Lake table with Parquet data and `DBT_MODEL` lineage.
4. Existing raw imports and query-derived Lake tables retain their current behavior and gain compatible origin records.
5. Any successful Lake-table content or membership change triggers an idempotent refresh of affected DuckDB and SQLite dataset environments.
6. Failed/cancelled dbt runs leave the previously published Lake table and environments intact.
7. All new routes, MCP tools/resources, repositories, workflows, storage adapters, and runner boundaries have the unit and integration coverage specified above.

## Open decisions to resolve before Stage 0 completes

1. Is a dbt project limited to one workspace, with a single default project per workspace, or can a workspace have several projects?
2. **Resolved:** model deletion retains its latest Lake table by default; removing output is an explicit Lake-table operation.
3. **Resolved:** dbt materialization refreshes affected workspace environments automatically through the coalesced outbox workflow.
4. **Resolved:** first expansion permits only server-allowlisted packages and controlled macros; arbitrary packages, hooks, and external network access remain disabled.
5. **Resolved:** revisions and run artifacts are retained for seven days; no storage quota is imposed initially.
3. Should model materialization automatically refresh every dependent dataset, or should the UI/API offer a manual mode? The recommended default is automatic, coalesced refresh.
4. What dbt features are allowed in the first release beyond table SQL models? The recommendation is none until execution isolation and storage lifecycle are proven.
5. What retention period applies to revisions, temporary Parquet exports, dbt logs, and JSON artifacts?
