# dbt Lake-tables remaining checklist

This checklist reflects the implemented core path and the remaining work needed
for a production-ready Stage 5 release. Items marked **Decision** need product
or platform direction before implementation; items marked **External** need a
real deployment environment.

## Release-critical

- [x] Vendor and pin approved dbt packages. The runner image resolves the six
  approved packages during its build and supplies its image-owned
  `dbt_packages/` directory to every materialization; the generated dbt lock
  file is retained in that immutable image layer.
- [x] **Decision — concurrency scope confirmed.** Permit one active
  materialization per workspace.
- [x] Add an end-to-end Compose integration test covering: create model →
  immutable revision → `dbt build` → DuckDB → DuckLake promotion → outbox-driven
  DuckDB/SQLite refresh. Run `python3 apps/api/tests/verify_dbt_lake_e2e.py` against
  a running Compose stack.
- [x] Add Compose failure integration coverage for failed dbt tests, timeout,
  cancellation, and registration failure after DuckLake promotion. The test
  installs a temporary PostgreSQL trigger to force the latter case, then checks
  both DuckLake and DuckDB/SQLite environments still expose the prior table.
  Run `python3 apps/api/tests/verify_dbt_lake_failure_paths.py` against a current
  Compose stack.
- [x] Add PostgreSQL migration tests for migrations `0016` onward, including
  one-active-run enforcement and retention indexes. Run
  `DATABASE_URL=<disposable-postgres-url> python3 apps/api/tests/verify_dbt_migrations.py`.
- [x] Make revision publication transactional/compensating. Model mutation,
  moving model revision references, revision publication, and updating the
  project's current revision now share one PostgreSQL transaction; failed
  storage copies or database publications remove the draft immediately when
  storage deletion succeeds (otherwise retention can retry it).

## dbt capability completion

- [x] Define an API/MCP contract for controlled dbt tests. Model requests accept
  only validated `not_null`, `unique`, and `accepted_values` definitions; the
  runner independently validates and renders platform-owned YAML for `dbt build`.
- [x] Add integration coverage for generated `source('learnsql_lake', ...)`
  declarations and upstream graph selection. The runner test creates a staged
  DuckDB Lake input and verifies `dbt build --select +final` builds both the
  source-reading parent and selected downstream model; it runs where dbt-duckdb
  dependencies are installed.
- [x] Define safe incremental options beyond the current
  `config(materialized='incremental')` allowlist. Models may use a single
  identifier `unique_key` only with DuckDB's `delete+insert` strategy; merge,
  predicates, and arbitrary adapter configuration remain disabled.
- [x] Add manifest/result validation that confirms the selected model produced
  the expected relation before promotion. The runner requires exactly one
  workspace model in the manifest, a successful matching `run_results` entry,
  and an expected relation alias before it uploads artifacts for promotion.

## Storage hardening

- [x] Keep dbt project revisions behind the S3/local `DbtProjectStore` contract.
  Git storage has been removed, so production Compose uses S3-compatible RustFS
  and local storage remains available for development and tests.
- [x] Make retention scheduling configurable and add metrics/log fields for
  candidates, purged payloads, failures, and duration. Set
  `DBT_RETENTION_INTERVAL_SECONDS` (60–604800; default one day); structured
  logs report the candidate, purge, failure, and duration counters.

## Operations and scale

- [x] Add Prometheus application-domain metrics for Lake promotion, targeted or
  full workspace refresh, retention purge, and API route-template request rate
  and duration. The metric boundary uses finite labels only; it never labels by
  workspace/run IDs, SQL, or object keys. Prometheus also scrapes the API's
  internal `/metrics` route in the opt-in Compose observability profile.

- [x] Execute the seven-day retention lifecycle drill in the available
  production-like environment. Completed 2026-08-21 in local Compose: an
  eight-day disposable run and superseded revision were purged from S3 and
  marked only after deletion, while a six-day-23-hour artifact and the current
  canonical Lake table remained available through DuckDB and SQLite. The worker
  cadence was restored to one day. Repeat in an actual deployment before its
  production cutover; see the [drill record](../docs/dbt_lake_disaster_recovery.md).

- [x] Optimize refreshes so only datasets affected by a retained Lake-table
  content change are rebuilt. Completed 2026-08-21: the dispatcher derives a
  table-targeted scope from `CREATED`, `UPDATED`, and `MATERIALIZED` outbox
  events, and the refresh activity copies the prior environment database then
  replaces only selected dataset relations. Deletions, membership changes, and
  unknown events safely retain the full-workspace refresh path. The Compose
  e2e test verifies a second, unrelated dataset remains available in DuckDB and
  SQLite after a targeted dbt refresh.

- [x] **External — execute and record the
  [recovery drill](../docs/dbt_lake_disaster_recovery.md)** in an isolated
  environment, including PostgreSQL/S3 restore and outbox replay. Completed
  2026-08-21; the recorded run verified immutable-revision S3 restoration,
  post-restore hydration, PostgreSQL restore, failed-promotion rollback, and
  coalesced outbox replay to both environments.
- [x] Add runner CPU/memory limits and a resource-exhaustion test. Compose caps
  the runner at one CPU/2 GiB of physical memory by default; dbt itself receives
  a validated 4 GiB process-level virtual-address-space cap, tested with an
  exhausting child process. Keeping the virtual cap above the cgroup cap lets
  dbt/DuckDB create their normal mappings without weakening the physical-memory
  boundary. The current enforced runtime limit is 25 minutes; no storage quota
  is required.
- [x] Run `python3 apps/api/tests/verify_dbt_lake_load.py` against the Compose
  stack to measure workspace refresh coalescing and the selected
  materialization-concurrency scope. Completed 2026-08-21: a transactional
  burst of 24 Lake-change events created one refresh job, and all 12 concurrent
  materialization-start requests were rejected while one workspace run was
  active (24.6 seconds end-to-end).
- [x] Migrate the dbt runner to a Python Temporal activity worker. Completed
  2026-08-21: the dedicated `learnsql-dbt-runner` queue has one activity slot
  per container; Rust retains run/Lake/outbox ownership, and the former HTTP
  runner boundary is removed. Compose end-to-end and failure-path tests pass.
  Retain one replica while queue/resource metrics and a distinct-workspace
  one-versus-two-replica benchmark are deferred. See
  [runner scaling evaluation](../docs/dbt_runner_scaling.md) and the deferred
  [implementation plan](dbt_runner_horizontal_scaling_plan.md).

## API and quality gates

- [x] Add an automated OpenAPI contract test that compares documented dbt paths
  and schemas with the Axum route surface, and maintain MCP parity in the same
  change. Run `python3 apps/api/tests/verify_dbt_api_contract.py` in CI.
- [x] Make the full Rust test suite runnable in CI by provisioning the DuckDB
  linker library. GitHub Actions now runs `cargo test --all-targets` with
  `DUCKDB_DOWNLOAD_LIB=1`, Mold, and Protobuf build dependencies. Local linked
  tests remain blocked in this environment by missing `-lduckdb`.
