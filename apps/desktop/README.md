# Desktop local runtime

The desktop app supports persistent local workspaces, SQLite table import, read-only
DuckDB queries, dbt projects with immutable model revisions, local builds and atomic
promotion, filesystem artifacts, job history, cancellation and crash recovery.
The existing React SQL editor and results viewer run in Tauri. Monaco and its
worker are bundled for offline use. The hosted web app retains its HTTP backend.

## Code boundaries

- `crates/engine/src/workspaces`: shared name validation, local workspace lifecycle,
  repository contract/SQLite adapter, and injected filesystem provisioning.
- `crates/engine/src/local_runtime`: SQLite metadata, exclusive runtime lease, task
  persistence, scheduling, retry policy, checkpoints and cancellation. It does not
  interpret feature payloads, import data, or promote dbt outputs.
- `crates/engine/src/query_execution`: shared output/error types and local query executor
  with an injectable SQL driver.
- `crates/engine/src/raw_assets/local_import.rs`: transactional SQLite table import and
  committed-write semantics. SQLite remains a metadata/import format, not a query engine.
- `crates/engine/src/dbt/local`: project/revision repositories, validation, build
  orchestration, artifact ownership and promotion reconciliation. Shared dbt models
  and execution policy are re-exported by the hosted API.
- `crates/engine/src/sql_engine/local_dbt.rs`: snapshot and promotion adapters.
  Target replacement, applied revision state and a task-specific receipt share one
  DuckDB transaction. Existing imported relations and other models cannot be replaced.
- `apps/desktop/python/local_execution.py`: local adapters for the existing hosted
  `DbtRunExecutor`, including snapshot hydration, controlled profiles and in-process
  dbt. Python receives a private database; it never opens the active workspace file.
- `apps/desktop/engine/src/runtime`: composition root, typed request delivery and feature
  dispatch. All runtime paths are injected by Tauri; no server credentials are used.
- `apps/desktop/src-tauri`: managed process ownership, fixed IPC command and exit handling.
- `apps/web/src/desktop`: workspace-bound client, polling subscription cleanup and UI.
- `apps/api/tests/desktop_support.py`: standard-library IPC/polling helpers.

Hosted `JobStatus`, query output/error types and workspace name helpers are
re-exported from the shared crate. Existing HTTP/MCP contracts are preserved.
Desktop IPC has no MCP endpoint; local MCP remains optional for the first release.

## Durability and recovery

The app data directory holds `metadata.sqlite`, a dedicated lock database and one
UUID-named directory per local workspace. Rust owns every active DuckDB writer.
The runtime lease prevents two processes from opening the same local root; the OS
releases the SQLite lock after a crash. Metadata uses WAL, foreign keys and full
synchronous commits. Versioned migrations reject a database from a newer app.

The worker claims persisted tasks transactionally and serializes execution. Queued
work survives reopening. Interrupted read-only queries resume within their persisted
attempt limit. Interrupted imports are marked failed and never blindly retried;
DuckDB rolls back uncommitted import transactions when the database reopens.
Checkpoints remain available for inspection. Failed workspace provisioning preserves
files and leaves the workspace unavailable instead of pretending it is ready.

Cancellation is persisted before interrupting a live task. A late cancellation
cannot overwrite a committed import's successful result. Repeated interrupt signals
cover the race between native handle registration and query startup. Graceful exit
cancels running work and joins the worker before releasing the runtime lease.

Local query connections deny database writes, external filesystem/network access,
extension installation and configuration changes. SQL query tasks are therefore
safe to replay. Result sets retain the shared 1,000-row cap. Imports run through a
separate feature capability and transaction, outside the query interface.

## Build on Windows or macOS

Use Python 3.12, Node 22, Rust and native Tauri prerequisites. Python is required
only on the build machine; frozen Python/dbt is bundled for application runtime.

```
python -m pip install --require-hashes -r apps/desktop/python/requirements.lock
python apps/desktop/scripts/prepare.py --target aarch64-apple-darwin
npm ci
npm --prefix apps/desktop run build
```

Windows target: `x86_64-pc-windows-msvc`. Intel macOS: `x86_64-apple-darwin`.
The sidecar statically links DuckDB. Native CI runs local workflows, crash recovery,
workspace isolation, the frozen dbt proof with an empty PATH, and installer builds.
The packaging proof is available under **Packaging diagnostics** in the desktop UI.
Its Python process uses a private run database; the proof does not promote results
into an active workspace.

Start **Desktop packaging proof** manually from the GitHub Actions tab to
build native desktop packages. Choose a **Desktop build target** for a single
platform, or leave it set to `all` to build all three. After the packaged
runtime checks pass, download the ad-hoc-signed app in its DMG from the workflow run's
**Artifacts** section. Choose `portia-macos-ARM64` for Apple Silicon or
`portia-macos-X64` for Intel.

## Verification

- Rust unit tests beside services/adapters cover migration rollback, exclusive
  ownership, provisioning failure, task state transitions, claim serialization,
  bounded retry, cancellation and interrupted-write behavior.
- `apps/api/tests/verify_desktop_local_runtime.py` tests actual sidecar imports,
  queries, persisted results, isolation, live cancellation, forced process death,
  safe restart and transactional rollback of an interrupted import.
- `apps/web/tests/workspaceClient.test.mjs` checks bound request identities and
  suppression of late subscription responses/errors after switching workspaces.
  A browser smoke check also verifies workspace creation/querying and result isolation
  with external asset requests blocked.
- Hosted API tests continue to cover the preserved HTTP/MCP behavior.

## Local dbt workflow

Create a dbt project, enter model SQL in the editor, choose a model name and save a
revision. A final editor statement delimiter is removed while quoted values and
comments are preserved; multi-statement models are rejected. **Build saved revision** queues that exact immutable revision. Concurrent
saves use an expected revision ID and report a conflict rather than overwriting
another edit. Models in the same project can use `ref('model')`. Imported tables
with identifier names are available as `source('portia_lake', 'table')`, and
quoted SQL can access other table names directly in `main`.

Tests support `not_null`, `unique`, and `accepted_values`. The local template
surface permits literal `ref`, `source`, `var` and the shared controlled `config`
options; arbitrary Jinja, hooks, and test-value templates are rejected. Package
macros remain unavailable until a vendored package bundle is added. Incremental
builds seed prior owned results into the private build schema before execution.
The requested target is promoted only after its upstream build and tests succeed.

Rust checkpoints and copies a consistent active database. The frozen Python process
hydrates all models from the saved revision into a managed project, builds in the
private database and emits normal dbt artifacts. Its connection configuration denies
external access/extension downloads and locks configuration. Rust independently
validates the artifacts before replacing the requested owned relation in `main`.

The promotion transaction also records the current applied revision and a receipt.
Startup reconciles processing dbt tasks against these receipts **before** generic
task recovery runs. A committed build becomes completed even if a late cancel or
process crash prevented the SQLite completion update. An interrupted, uncommitted
build is failed and never blindly retried. A failed promotion rolls back its relation,
ownership and receipt changes together.

Artifacts persist under each workspace's generated `artifacts/dbt/<task-id>` directory.
The UI reads only manifest, run results and log filenames, scoped through the task's
workspace. Responses explicitly indicate truncation beyond 256 KiB. Runtime logs
remain available after failed builds. Artifact cleanup/retention is not automated yet.

The Python process watches an inherited pipe using an unbuffered read. If the engine
crashes, EOF terminates Python; normal shutdown/cancellation also kills and reaps it.
PyInstaller multiprocessing startup support is enabled before CLI parsing. Metadata
migrations upgrade existing version-one workspaces and preserve their task history.

## Additional verification

- `apps/api/tests/verify_desktop_dbt.py` exercises the frozen runtime, immutable
  revisions and `ref` graphs, incremental builds, failed tests, ownership conflicts,
  artifact isolation, live cancellation, parent-process death, post-commit receipt
  reconciliation and upgrades from version-one metadata.
- Rust unit tests cover optimistic saves, immutable revisions, promotion idempotency,
  receipt-write failure rollback, cancellation and bounded/symlink-safe artifact reads.
- Python adapter tests cover controlled profiles, private snapshots and empty YAML arrays.
- Native CI also runs these checks against the macOS `.app` runtime artifacts and a
  temporary Windows NSIS installation via `scripts/verify_distribution.py`.

These checks validate packaged runtime artifacts. GUI launch, signing and
clean-machine acceptance remain separate release gates.

## Remaining approved work

The full architecture remains incomplete. Local datasets and DuckLake catalogs,
provider imports, additional environment services and their SQLite adapters still
need implementation. Their execution and compensation must remain feature-owned.
Pinned DuckDB extension bundles, vendored dbt packages, artifact retention and native
process-resource-limit enforcement also need release work.

The frontend client supports local workspaces. Remote discovery and server
authorization, OS credential storage, authenticated HTTP transport and local/remote
switching remain. The server's development auth is not desktop authorization.

Windows/macOS native launch, clean-machine offline installation, interruption of
additional job types, remote authorization isolation, signing and distribution
validation still need native acceptance. The macOS CI artifact uses an ad-hoc signature. Developer ID signing and Apple notarization are required for normal Gatekeeper distribution.

Automatic synchronization, hosted-data migration into local workspaces, and a
background service surviving application exit remain excluded.
