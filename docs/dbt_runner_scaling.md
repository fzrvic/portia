# dbt runner horizontal-scaling evaluation

**Implementation (2026-08-21):** `dbt-runner` is a dedicated Python Temporal
activity worker. It uses the `portia-dbt-runner` queue with one activity slot
per container; no custom queue-and-lease system is used. Retain one replica
until load measurements justify a second.

## Evidence considered

The Compose load check (`python3 apps/api/tests/verify_dbt_lake_load.py`) ran
on 2026-08-21 and showed the required workspace behaviour:

| Check | Result |
| --- | --- |
| Lake-change refresh coalescing | A single committed burst of 24 events produced one workspace refresh job. |
| Materialization admission | All 12 simultaneous requests were rejected with `409 Conflict` while one workspace run was active. |
| End-to-end check duration | 24.6 seconds, including project/model setup, initial materialization, refresh, contention, and cancellation. |

This is a correctness and admission result, not a runner-throughput benchmark.
It does not measure queue wait, CPU saturation, memory high-water mark, or
parallel runs from distinct workspaces.

## Current topology assessment

One active run per workspace is enforced by PostgreSQL, so separate workspaces
can legitimately materialize at the same time. The Rust workflow performs
prepare and Lake-promotion activities on `portia-jobs`; it schedules the
immutable execution request to the Python worker on `portia-dbt-runner`.
Python only hydrates S3 inputs, runs dbt, and uploads artifacts. Rust retains
run status, Lake metadata, and outbox ownership.

Temporal provides durable queueing, cancellation, and worker distribution. The
Python worker has `max_concurrent_activities=1`, so one replica runs one dbt
process and two replicas run at most two independent processes. Each instance
remains capped at one CPU and 2 GiB physical memory. No FastAPI/HTTP runner,
permit table, lease reaper, or capacity dispatcher remains.

## Remaining prerequisites for a scale-out rollout

Rust/Python activity interoperability, cancellation, heartbeat-timeout
recovery, and the prepare → Python execution → Rust promotion split are
complete. Before increasing replicas:

1. Expose Temporal queue/worker metrics plus dbt duration and outcome,
   container CPU throttling, and memory high-water/OOM events.
2. Run a distinct-workspace load test at one and two replicas. Compare
   throughput, p50/p95 queue wait, p50/p95 run duration, failure rate, CPU
   throttling, and memory high-water mark. Keep the same one-CPU/2-GiB limit
   per replica during the comparison.
3. Enable an additional replica only when sustained production demand exceeds
   the single-runner capacity and the two-replica result improves queue wait
   without increasing failure rate or exhausting the host resource budget.

The proposed collection stack, metric contract, dashboards, and staged
implementation are in the [service observability plan](../plan/service_observability_metrics_plan.md).

Until then, operators may tune the existing single runner's CPU, physical
memory, virtual-address-space, and timeout settings through the documented
environment variables. Those are vertical-capacity changes and must be tested
with the same safety limits.
