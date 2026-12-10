# dbt runner horizontal-scaling plan

**Status:** Temporal-worker migration completed 2026-08-21. Capacity metrics
and a multi-replica benchmark remain deferred pending sustained demand.

The Python dbt runner is a dedicated Temporal activity worker. Temporal is the
durable queue and horizontal-distribution mechanism; LearnSQL does not build a
custom queue-and-lease system.

## Goal and invariants

Scale dbt materialization across runner replicas while preserving:

- at most one active materialization per workspace, enforced by PostgreSQL;
- one dbt activity execution slot per runner container by default;
- durable queueing, cancellation, and activity delivery through Temporal;
- Rust ownership of Lake promotion, lineage, outbox publication, and run state;
- Python ownership only of isolated dbt execution, S3 worktree hydration, and
  artifact upload; and
- the current explicit no-generic-retry policy once dbt execution may have
  started.

## Target execution topology

```text
REST / MCP start request
  → Rust creates QUEUED materialization run
  → Rust DbtMaterializationWorkflow
      → Rust prepare activity
      → Python dbt activity on `learnsql-dbt-runner`
      → Rust Lake-promotion activity
```

All Python runner replicas poll the same dedicated Temporal task queue. A
single replica configured with one activity slot handles one dbt run; two such
replicas allow Temporal to distribute two independent workspace runs. The
existing workspace run constraint still rejects a second queued or running run
for the same workspace.

## Stage 1 — interoperability proof (complete)

Before migrating production execution, prove Rust-to-Python activity
compatibility using the existing JSON request/result contract.

- Add `temporalio` to the runner image and a minimal Python worker that polls
  `learnsql-dbt-runner`.
- From a Rust workflow, schedule a named Python activity with a restricted
  `DbtRunRequest` and decode its `DbtRunResult`.
- Verify cancellation reaches the Python activity, temporary worktrees are
  removed, and 15-second heartbeats let Temporal detect a lost worker within
  the configured 60-second heartbeat timeout while retaining the 25-minute
  dbt execution budget.
- Verify a lost runner does not cause duplicate Lake promotion; the workflow
  retains the existing one-attempt policy for execution that may have started.

**Verification:** focused Python request/resource tests, `cargo check --tests`,
and the Compose dbt Lake end-to-end and failure-path suites passed. The
failure-path suite covers cancellation, failed promotion, and a deliberate
lost-runner heartbeat-timeout recovery. The no-retry policy leaves the prior
Lake table canonical after that interruption.

## Stage 2 — split the materialization workflow (complete)

Refactor the current Rust activity into cohesive steps:

```text
apps/api/src/workflows/dbt_materialization.rs
  orchestrates prepare → Python execution → promotion

apps/api/src/workflows/activities.rs
  prepare: validate/start run and construct DbtRunRequest
  promote: import DuckDB relation, register Lake lineage/outbox, complete run

apps/dbt-runner/temporal_worker.py
  Python Temporal activity: hydrate revision, stage Lake inputs, dbt build,
  validate artifacts, upload S3 output, return DbtRunResult
```

Keep domain rules in Rust: the Python worker must not write materialization-run
status, Lake metadata, or outbox rows. It receives only the prepared immutable
request and returns only validated execution artifacts.

Remove the superseded HTTP-only boundary after migration verification:

- FastAPI/uvicorn runner endpoint and health protocol;
- `HttpDbtRunner` and its HTTP configuration; and
- HTTP-specific runner failure mapping.

## Stage 3 — capacity and observability (deferred)

Configure each Python Temporal worker with one activity execution slot. The
pinned Temporal Server 1.24.2 exporter supplies queue-manager and poller series
but not reliable per-task-queue backlog or queue-age values; add a
version-tested queue-wait source before using those capacity signals. Collect
container CPU throttling, memory high-water mark, and OOM events from deployment
monitoring. Emit structured dbt duration/outcome logs with run and workspace IDs.

No custom runner permit tables, lease reaper, or capacity dispatcher are
required.

## Stage 4 — benchmark and rollout (deferred)

Add a Python Compose benchmark under `apps/api/tests/` that submits equivalent
materializations from two distinct workspaces.

1. Run one runner replica with one activity slot.
2. Run two replicas polling `learnsql-dbt-runner`, each with one activity slot.
3. Compare throughput, p50/p95 Temporal queue wait, p50/p95 dbt duration,
   failure rate, CPU throttling, memory high-water mark, and host budget.
4. Enable a second production replica only if it materially reduces queueing
   without increasing failures or exceeding the host resource budget.

## REST and MCP assessment

No new user-facing operation is required, so this migration makes no OpenAPI or
MCP schema/resource/tool change. REST and MCP continue to return
`202 Accepted` and expose the existing queued/running/terminal materialization
states. Documentation must clarify that `QUEUED` can mean waiting on the
Temporal dbt-runner task queue. If queue-wait metadata becomes public, add the
same read-only field to REST/OpenAPI and the MCP materialization resource/tool,
with contract coverage.
