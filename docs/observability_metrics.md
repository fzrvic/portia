# Prometheus observability metrics

Portia exposes Prometheus metrics through an opt-in local Compose profile.
The endpoints are internal Compose targets; only Prometheus has a host port by
default.

Start the stack with:

```bash
docker compose --profile observability up -d
```

Open `http://localhost:9090/targets` to confirm that all six targets are
healthy. Scrape configuration lives in
[`apps/observability/prometheus.yml`](../apps/observability/prometheus.yml).

## Endpoints

| Process | Internal endpoint | What it provides |
| --- | --- | --- |
| API | `api:4000/metrics` | API request metrics |
| Rust worker | `worker:9090/metrics` | Temporal Rust SDK worker/task-poller metrics |
| Rust worker | `worker:9091/metrics` | Lake promotion, workspace refresh, and retention metrics |
| Python dbt runner | `dbt-runner:9100/metrics` | dbt activity duration, outcome, and active slot metrics |
| Python orchestrator | `orchestrator:9101/metrics` | Orchestrator readiness and smoke activity metrics (`/healthz`, `/readyz` on same port) |
| Temporal Server 1.24.2 | `temporal:8000/metrics` | Temporal Server/matching service metrics |

`PROMETHEUS_METRICS_ADDRESS` configures the Temporal SDK listener (default
`0.0.0.0:9090`). `PROMETHEUS_APPLICATION_METRICS_ADDRESS` configures the
worker application listener (default `0.0.0.0:9091`).
`PROMETHEUS_METRICS_PORT` configures the dbt runner listener (default `9100`).
`ORCHESTRATOR_HEALTH_PORT` configures the Python orchestrator probe and metrics listener (default `9101`, serving `/healthz`, `/readyz`, and `/metrics`).

## Portia metric contract

| Metric | Type | Labels | Producer |
| --- | --- | --- | --- |
| `portia_http_server_requests_total` | counter | `route`, `method`, `status_class` | API |
| `portia_http_server_duration_seconds` | histogram | `route`, `method`, `status_class` | API |
| `portia_lake_promotion_total` | counter | `outcome` | Rust worker |
| `portia_workspace_refresh_total` | counter | `scope`, `outcome` | Rust worker |
| `portia_workspace_refresh_duration_seconds` | histogram | `scope`, `outcome` | Rust worker |
| `portia_retention_purge_total` | counter | `kind`, `outcome` | Rust worker |
| `portia_dbt_materialization_total` | counter | `outcome` | Python dbt runner |
| `portia_dbt_execution_duration_seconds` | histogram | `outcome` | Python dbt runner |
| `portia_dbt_runner_active_slots` | gauge | none | Python dbt runner |
| `portia_orchestrator_worker_ready` | gauge | none | Python orchestrator |
| `portia_orchestrator_smoke_activities_total` | counter | `outcome` | Python orchestrator |
| `portia_orchestrator_smoke_activity_duration_seconds` | histogram | `outcome` | Python orchestrator |

Allowed values are finite: refresh `scope` is `full` or `targeted`; outcomes
currently include `completed`, `failed`, and (for dbt execution and orchestrator smoke activities) `cancelled`.
Retention `kind` is `artifact`, `revision`, or `all`.

Metric labels must never include workspace, project, model, or run IDs; SQL,
object keys, credentials, and unbounded error text are also prohibited. Use
structured logs for those diagnostic facts under access controls.

## Scope and follow-up work

This first slice intentionally provides direct Prometheus scraping. It does not
yet provide infrastructure metrics, dashboards, alerts, traces, or log
aggregation. Those deferred items and the future OpenTelemetry Collector
migration are tracked in the
[observability plan](../plan/service_observability_metrics_plan.md).

## Temporal Server 1.24.2 task-queue metrics

The local pinned `temporalio/auto-setup:1.24.2` image is configured with
`PROMETHEUS_ENDPOINT=0.0.0.0:8000` and `PROMETHEUS_TIMER_TYPE=histogram`.
Prometheus scrapes it as the `temporal-server` job.

The following metric families were verified from that exact image:

| Need | Series | Interpretation |
| --- | --- | --- |
| Task-queue manager loaded | `loaded_task_queue_count`, `loaded_physical_task_queue_count`, `loaded_task_queue_partition_count` | Matching-service queue-manager state; not queued work count |
| Task queue observed by Matching | `task_queue_started` | Counter labelled by `namespace`, `taskqueue`, and `task_type`; the dbt queue is emitted as `portia_dbt_runner` (underscores) |
| Poller count | `temporal_num_pollers` | Gauge labelled by `task_queue` and `poller_type`, where available |
| Poller lifecycle | `temporal_poller_start` | Poller-start counter |
| Service request health | `service_latency`, `service_latency_userlatency`, `temporal_request_latency` | Server RPC latency; do not interpret as task schedule-to-start latency |

Temporal 1.24.2's stock server endpoint does **not** expose a reliable
per-task-queue backlog-depth or queue-age/schedule-to-start metric. Do not
derive either from `task_queue_started`, loaded-queue gauges, or RPC latency.
For capacity decisions, retain the application dbt duration/outcome metrics and
add an explicit, version-tested queue-wait observation (or a supported Temporal
task-queue exporter) before defining a backlog or queue-age alert.
