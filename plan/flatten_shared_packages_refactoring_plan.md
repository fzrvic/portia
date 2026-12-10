# Flatten shared packages into apps/api/src

Status: implemented on 2026-11-14 following the user's approval to apply this plan.

## Objective and scope

Move every child module of `apps/api/src/shared/` directly under `apps/api/src/`, then remove `shared/mod.rs` and the empty `shared/` directory. Retain the single `learnsql-api` crate, existing package names, internal file organization, interfaces, and behavior.

The inspected tree contains eight public child modules across 36 Rust files, including the parent `mod.rs`. Currently, 59 Rust files reference `shared::`; that count is an inventory snapshot rather than an acceptance criterion.

Implementation covers Rust source and imports, architecture tests, active architecture documentation, agent instructions, and OpenSpec configuration. Repository naming and the internal organization of `sql_engine`, `storage`, and `temporal` remain outside this refactor. Preserve unrelated worktree changes, including existing edits to architecture documentation and OpenSpec configuration.

## Target placement and responsibilities

| Current location | Target location | Responsibility |
| --- | --- | --- |
| `src/shared/error.rs` | `src/error.rs` | Existing HTTP/MCP error mapping and response helpers |
| `src/shared/job_status.rs` | `src/job_status.rs` | Common job lifecycle status and parsing |
| `src/shared/observability.rs` | `src/observability.rs` | Metrics, telemetry recording, and HTTP middleware |
| `src/shared/schema.rs` | `src/schema.rs` | Relation/column schema types, validation, and conversion |
| `src/shared/workload.rs` | `src/workload.rs` | Workload budgets, permits, and concurrency limiting |
| `src/shared/sql_engine/` | `src/sql_engine/` | DuckDB/SQLite drivers, provisioning, catalog, and reconciliation adapters |
| `src/shared/storage/` | `src/storage/` | Object storage, local raw files, and cleanup adapters |
| `src/shared/temporal/` | `src/temporal/` | Temporal client, task types, dispatch persistence, cancellation, and reconciliation |

Resulting top-level layout:

```text
apps/api/src/
  lib.rs
  main.rs
  architecture_tests.rs
  bin/
  datasets/
  dbt/
  environments/
  lake/
  lake_refresh/
  query_execution/
  raw_assets/
  workspaces/
  error.rs
  job_status.rs
  observability.rs
  schema.rs
  workload.rs
  sql_engine/             # preserve existing children
  storage/                # preserve existing children
  temporal/               # preserve existing children
  routes/
  mcp/
  workflows/
```

Folders still represent cohesive Rust modules. Flattening removes a namespace; it does not merge distinct responsibilities into one file or require workspace crates.

## Boundaries and dependency decisions

- Keep feature models, services, repositories, and capability files with their current owners. HTTP remains in `routes/`, MCP in `mcp/tools/`, and Temporal workflows/activities in `workflows/`.
- Keep `temporal/` distinct from `workflows/`: the former provides client/task infrastructure; the latter hosts workflow definitions and activities.
- Keep trait contracts, injectable collaborators, mocks, and package-level re-exports intact. No new traits or wrapper services are needed for a namespace change.
- Preserve existing infrastructure-to-feature dependencies. For example, SQL engines consume environment and Lake types, storage cleanup implements a workspace contract, and Temporal code references refresh and workflow capabilities. Do not add a blanket rule prohibiting these dependencies as part of this move.
- Preserve model/service restrictions on delivery frameworks and direct SQL. Keep repository contract restrictions on SQLx and concrete storage/SQL-engine adapters effective after rewriting import paths.
- `error.rs` remains a transport helper despite its root placement. Moving it does not make HTTP/MCP errors appropriate model or service dependencies.
- Keep existing directory-package public APIs stable beneath their new root paths. Use `crate::schema`, `crate::storage`, and `crate::temporal` rather than restoring a generic `shared` namespace.

## Implementation sequence

1. **Record the baseline.** Inspect Git status, inventory all eight modules and their consumers, and confirm target paths remain unused. Run existing Python architecture checks and Rust tests. Record pre-existing failures separately; do not overwrite unrelated edits.
2. **Move and register all modules together.** Move the three directories and five files, add their `pub mod` declarations to `src/lib.rs`, and remove `pub mod shared;` plus `shared/mod.rs`. Preserve nested module visibility and re-exports.
3. **Update consumers in the same coherent change.** Rewrite `crate::shared::<module>`, `learnsql_api::shared::<module>`, and local `shared::<module>` references. Update `AppState`, the API binary, the worker, feature code, delivery, workflow activities, and the moved packages themselves. Expand grouped imports such as `shared::{self, ...}` carefully; import the required root modules explicitly and preserve aliases. Audit relative `super::` paths and file-relative resource references rather than globally reducing their depth.
4. **Adapt architecture checks with the move.** Update `src/architecture_tests.rs` and `tests/verify_architecture_boundaries.py` as described below. This is necessary before expecting the first post-move architecture run to pass.
5. **Align active guidance.** Update `AGENTS.md`, `GEMINI.md`, `docs/code_organization_and_design.md`, and `openspec/config.yaml`. Describe reusable capability modules directly under `src/`, update the architecture diagram and examples, and change the `JobStatus` location. Replace the current implementation guidance that puts reusable infrastructure under `src/shared/`. Preserve unrelated product and compatibility guidance. Leave archived OpenSpec changes and historical plans intact as historical records.
6. **Verify and review.** Run the checks below, inspect move-aware diffs, and confirm no behavioral changes or incidental formatting churn. Format only touched files or use formatter settings that avoid recursively reformatting unrelated child modules.

For this small namespace refactor, move and rewrite all consumers in one working-tree change. Do not add temporary `shared` compatibility re-exports. In-tree consumers are migrated together; external Rust consumers of `learnsql_api::shared::*`, if any, would need the new paths. That Rust source compatibility change is separate from HTTP/MCP compatibility.

## Unit tests and architecture verification

Keep existing unit tests co-located with their moved code. Preserve coverage for schema validation and JSON shape, job status parsing and lifecycle predicates, telemetry labels, workload budgets/limits and fake permits, query read-only enforcement and result limits, storage safety, and Temporal dispatch/cancellation/reconciliation success and failure paths. Preserve existing mock-based feature service tests. Add behavior tests only if implementation changes reveal a real gap; a file move does not justify duplicating existing tests.

Update both Rust and Python architecture suites to:

- Assert that `src/shared/` is absent and the eight replacement files/directories exist and are publicly declared in `lib.rs`.
- Keep the explicit eight-feature inventory separate from reusable infrastructure. Replace `shared` in the root-directory exclusion/classification logic with `sql_engine`, `storage`, and `temporal`; keep `bin`, `routes`, `mcp`, and `workflows` recognized as hosts. Standalone `.rs` utility modules must not be mistaken for feature directories.
- Keep feature-only scans limited to the eight features, so infrastructure SQL and delivery middleware do not become false violations.
- Replace obsolete forbidden-import checks for `shared::storage` and `shared::sql_engine` with checks covering the new root-qualified imports. Include grouped import forms in that assessment; deleting the old checks without an equivalent would weaken repository contract enforcement.
- Add a stale-namespace check across production and test Rust source for removed `shared` declarations/imports, including qualified and grouped forms. Test fixture strings that intentionally describe forbidden imports should be handled explicitly.

Put Python verifier unit tests in `apps/api/tests/test_architecture_boundaries.py` if introducing or changing reusable classification/import-detection helpers. Use temporary fixture trees/files to cover valid root infrastructure, missing moved modules, stale qualified/grouped imports, forbidden adapter imports in repository contracts, and an unexpected root directory. Keep Rust architectural assertions in `src/architecture_tests.rs`; no new API endpoints or API transport helpers are required.

## HTTP, MCP, persistence, and deployment impact

HTTP routes, OpenAPI schemas, status codes, authentication, and serialized responses remain unchanged. MCP tools, resources, resource templates, input/output schemas, advertised capabilities, transport, authentication, and protocol error semantics remain unchanged; only implementation imports move. Preserve HTTP/MCP delegation to the same services and run existing MCP discovery/contract unit tests with the Rust suite.

No PostgreSQL migrations, persisted JSON changes, storage path changes, Temporal workflow/activity identifiers, queues, browser changes, or deployment configuration changes are required. Keep storage constants and workflow registration behavior unchanged even though source files move. No data rollout or compensation workflow is needed. Rollback consists of reversing the source moves and associated imports, checks, and active documentation updates without discarding unrelated work.

## Verification and acceptance

Run from the repository root during implementation:

```bash
python3 apps/api/tests/verify_architecture_boundaries.py
# If verifier helper unit tests are added:
python3 -m unittest discover -s apps/api/tests -p 'test_architecture_boundaries.py'
cargo test --manifest-path apps/api/Cargo.toml --all-targets
git diff --check
```

The all-targets run must compile the library, API, worker, and other binary targets and pass the existing behavior and MCP tests. Parse `openspec/config.yaml` with an available YAML parser, preserving its schema and artifact-rule structure. Search active source and guidance for stale `shared::`, `mod shared`, and `src/shared/` references; exclude historical artifacts and deliberate forbidden-path test fixtures from the acceptance audit.

Acceptance requires all eight modules at the root, no compatibility namespace, all in-tree imports migrated, unchanged nested APIs and runtime contracts, passing boundary and Rust tests, and aligned active documentation. Environment-dependent API, workflow, and storage integration tests are only necessary if review uncovers changes beyond source placement; document unavailable prerequisites when such checks are needed. Web tests are not required for an unchanged browser.

Implementation validation: all eight modules moved directly under `src/`; the former namespace was removed; imports, active documentation, agent guidance, and OpenSpec configuration were updated. All 219 Rust tests passed with `cargo test --manifest-path apps/api/Cargo.toml --all-targets --offline --quiet`. All 11 Python architecture checks and 7 verifier regression tests passed. OpenSpec YAML parsed successfully. HTTP/MCP behavior and persisted layouts were unchanged; environment-dependent integration drills and web checks were unnecessary for this source-placement change.
