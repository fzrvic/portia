# Service observability and dbt-runner metrics plan

**Status:** Prometheus-first application metrics implemented. Live Compose
verification, dashboards/alerts, OTel Collector, Grafana, Loki, Tempo,
infrastructure exporters, and production backends remain deferred.

## Decision

Implement direct Prometheus scraping first: the Rust worker exposes Temporal
SDK metrics on its internal endpoint and the Python runner exposes dbt outcome,
duration, and active-slot metrics. An opt-in Compose Prometheus service scrapes
both. Keep the OTel Collector architecture below as the planned upgrade path;
do not add its services or dependencies in this slice.

The following is the deferred target architecture, to adopt after the
Prometheus-first slice proves the metric contract and operating needs:

```text
API / Rust worker / Python dbt runner
        └─ OTLP metrics, traces, and structured logs
                          ↓
                  OTel Collector gateway
                   ↙       ↓       ↘
        Prometheus metrics  Tempo traces  Loki logs
                         ↓
                      Grafana

Temporal Server, PostgreSQL exporter, cAdvisor, and node/container telemetry
        └─ Prometheus scrape → Prometheus → Grafana
```

For that future architecture, the Collector is the collector, processor, and
exporter boundary. Prometheus is the local metrics store and query engine, not
the eventual application-ingestion contract. In a production platform, retain
OTLP into the Collector and replace Prometheus/Loki/Tempo storage with managed
Prometheus/Mimir, Loki, and Tempo or an approved vendor.

## Why this stack

- One OTLP endpoint keeps Rust, Python, and future services independent of a
  backend and avoids every runner replica needing a separately discovered
  Prometheus scrape target.
- Prometheus and Grafana are small, familiar local dependencies for the
  Compose benchmark and supply PromQL, recording rules, and alert rules.
- Temporal already exposes SDK metrics and server metrics suitable for a
  Prometheus/OTel pipeline. Keep its built-in measurements separate from
  LearnSQL domain metrics.
- Loki and Tempo are part of the same investigation path but are not a
  prerequisite for the first metrics dashboard. Enable them in the Compose
  `observability` profile so ordinary development remains lightweight.

## Bounded contexts and ownership

`Observability` is a cross-cutting infrastructure context. It reports facts;
it does not decide materialization admission, retries, Lake promotion, or
retention.

| Producer | Owns its observations | Must not include |
| --- | --- | --- |
| API | HTTP request rate, latency, errors, active requests | raw URL, token, workspace ID, query SQL |
| Rust workflow worker | workflow/activity lifecycle, refresh and retention outcomes | model SQL, run ID as a metric label |
| Python dbt runner | activity schedule-to-start wait, dbt duration, outcome, active slot | workspace/project/run ID as a metric label, credentials |
| Temporal Server/SDK | task-queue, poller, activity, and workflow internals | application-domain interpretations |
| Infrastructure exporters | container CPU, memory, throttling, restart/OOM, PostgreSQL/RustFS health | customer data |

Run and workspace IDs belong in structured logs and trace attributes subject to
access controls, not metric labels. Metric attributes are bounded to service,
environment, task queue, workflow/activity type, outcome, error class, route
template, and container name.

## Initial metric contract

Use seconds for duration histograms and cumulative counters. Names below are
the LearnSQL-owned contract; Temporal SDK/server names are discovered and
documented during the compatibility spike rather than copied into application
alerts.

| Metric | Type | Attributes | Purpose |
| --- | --- | --- | --- |
| `learnsql_dbt_materialization_total` | counter | `outcome`, `failure_class` | completed, failed, cancelled runs |
| `learnsql_dbt_execution_duration_seconds` | histogram | `outcome` | dbt subprocess duration |
| `learnsql_dbt_schedule_to_start_seconds` | histogram | `task_queue` | Temporal wait before Python activity starts |
| `learnsql_dbt_runner_active_slots` | up/down counter or observable gauge | `service_instance_id` | verify one activity slot per runner |
| `learnsql_dbt_artifact_upload_duration_seconds` | histogram | `outcome` | S3 artifact upload pressure |
| `learnsql_lake_promotion_total` | counter | `outcome` | promotion/rollback safety |
| `learnsql_workspace_refresh_total` | counter | `outcome`, `scope` | full vs targeted refresh results |
| `learnsql_workspace_refresh_duration_seconds` | histogram | `scope`, `outcome` | downstream refresh cost |
| `learnsql_lake_change_events_coalesced_total` | counter | `scope` | coalescing effectiveness |
| `learnsql_retention_purge_total` | counter | `kind`, `outcome` | revision/artifact lifecycle health |
| `learnsql_http_server_duration_seconds` | histogram | `route`, `method`, `status_class` | public API health |
| `learnsql_http_server_requests_total` | counter | `route`, `method`, `status_class` | public API rate/errors |

`failure_class` is a bounded domain value such as `validation`, `dbt_build`,
`timeout`, `cancelled`, `artifact`, `promotion`, `temporal`, or `unknown`.
Never label by an error message.

## Temporal and infrastructure collection

1. **Temporal Server:** enable and scrape the server's Prometheus metrics in
   the self-hosted deployment. Completed for pinned 1.24.2: `task_queue_started`,
   loaded queue gauges, `temporal_num_pollers`, and `temporal_poller_start` are
   available. Its stock exporter has no reliable per-task-queue backlog or
   schedule-to-start/queue-age series; add a version-tested queue-wait source
   before defining those alerts.
2. **Rust worker:** configure the existing Temporal Rust SDK telemetry runtime
   to export OTLP to the Collector. Keep the SDK's worker metrics distinct from
   custom domain metrics.
3. **Python runner:** add `temporalio[opentelemetry]`, configure its runtime
   telemetry to emit OTLP, and create custom activity meters for the domain
   metrics above. Set resource attributes once at process startup:
   `service.name`, `service.version`, `service.instance.id`, deployment
   environment, and Temporal namespace.
4. **Containers:** run cAdvisor in the Compose observability profile and
   scrape it with Prometheus for CPU usage/throttling, memory working set,
   limit, restart count, and cgroup OOM signals. Production uses the equivalent
   orchestrator/node metrics rather than cAdvisor.
5. **Datastores:** add `postgres_exporter`; scrape Temporal Server and RustFS
   metrics only after their supported endpoints and authentication model are
   verified. Do not expose metrics ports on the public network.

## Local Compose reference topology

Add an opt-in `observability` profile and a `monitoring` internal network:

- `otel-collector` (OTLP gRPC `4317`, OTLP/HTTP `4318`, health endpoint)
- `prometheus` (scrapes Collector exporter, Temporal, cAdvisor,
  postgres_exporter, and Collector self-metrics)
- `grafana` (provisioned Prometheus datasource and dbt-runner dashboard)
- `cadvisor` and `postgres_exporter`
- optional `loki` and `tempo`, enabled with the same profile

Only Grafana may have an explicitly configured local host port. OTLP and
exporter endpoints remain on the internal network. Production uses TLS/mTLS or
workload identity between applications and the Collector.

## Dashboards, alerts, and benchmark gates

Create one `dbt materialization capacity` dashboard with:

1. Temporal queue backlog and schedule-to-start p50/p95 for
   `learnsql-dbt-runner`.
2. Materialization throughput, failure/cancellation ratio, and dbt p50/p95.
3. Active slots per runner, CPU utilization/throttling, memory working set,
   limit, and OOM/restarts.
4. Lake promotion/refresh success and duration to detect downstream pressure.

Initial alerts: no runner poller/active worker while backlog exists; p95
schedule-to-start above the agreed operating threshold for 10 minutes; runner
OOM/restart; materialization failure ratio above threshold; and Temporal
heartbeat-timeout failures above zero outside a planned drill.

The scale benchmark records one- and two-replica results using the same metric
queries and host limits. A second replica is eligible only when queue wait
improves materially without increased failures, throttling, OOMs, or host
budget breach.

## Staged implementation

### Stage 1 — Prometheus-first foundation (implemented; live verification pending)

- Expose the Rust worker's pinned Temporal SDK Prometheus exporter on its
  internal listener, tagged only with `service=learnsql-worker`.
- Expose Python runner counters for terminal outcome, duration histograms, and
  its active-slot gauge on an internal listener.
- Add `apps/observability/prometheus.yml` and an opt-in `observability`
  Compose profile. The default stack has no monitoring dependency.
- Validate runner metric-port configuration with unit tests and validate the
  profile during Compose integration verification.
- Record application-domain Lake promotion, targeted/full refresh, retention,
  and API route-template metrics through the Rust `Observability` infrastructure
  module. Prometheus scrapes the API's internal `/metrics` endpoint.

### Stage 2 — deferred OTel foundation and application metrics

- Add an `apps/api/src/services/observability/` boundary with metric factories
  and bounded value objects for outcomes/failure classes; inject it into
  activities rather than constructing instruments in domain code.
- Instrument the Rust workflow/activities and Python runner with the initial
  metric contract and JSON logs. Measure queue wait from Temporal activity
  scheduling metadata, not from database timestamps.
- Unit-test metric attributes and outcome mapping; integration-test one
  successful, failed, cancelled, and heartbeat-timeout run through an OTLP
  test collector.

### Stage 3 — Temporal and infrastructure telemetry

- Complete the Rust and Python Temporal SDK OTLP compatibility spikes.
- Enable Temporal Server scrape configuration; verify task-queue metric names
  against the pinned Temporal version.
- Add cAdvisor/PostgreSQL collection and dashboard panels. Test that metrics
  cannot contain a workspace ID, run ID, SQL, token, or object key.

### Stage 4 — operations and scale gate

- Provision dashboard and alerts, document runbooks for backlog, OOM, and
  heartbeat-timeout incidents.
- Extend the Python Compose benchmark to export the required query results.
- Execute the one- and two-replica benchmark and record the decision in
  `docs/dbt_runner_scaling.md`.

## API and MCP assessment

This is internal operational telemetry. It introduces no REST route, OpenAPI
schema, MCP tool, resource, or capability change. If queue wait or capacity is
later exposed to users, add it as the same read-only field to REST/OpenAPI and
the MCP materialization resource with contract coverage.
