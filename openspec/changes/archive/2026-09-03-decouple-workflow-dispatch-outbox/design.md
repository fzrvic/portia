## Context

See [proposal.md](proposal.md) for motivation. Currently, 6 Postgres job repository adapters invoke static `PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &dispatch_envelope)` within their entity insert transactions. The port trait `WorkflowDispatchOutboxRepository` already defines `async fn enqueue(&self, envelope: &WorkflowDispatchEnvelope) -> Result<(), String>`.

## Goals / Non-Goals

**Goals:**
- Eliminate all outbox writes and domain command dependencies from the 6 job repositories (`dataset_job.rs`, `dbt_materialization.rs`, `google_drive_job.rs`, `lake_job.rs`, `raw_job.rs`, `workspace_lake_refresh.rs`), making them pure single-table CRUD adapters.
- Shift workflow dispatch envelope construction and outbox recording into application services (`DatasetApplicationService`, `LakeApplicationService`, `LakeChangeDispatcher`, `DbtProjectApplicationService`, `GoogleDriveImportManager`, `KaggleImportManager`).
- Encapsulate `enqueue_conn` as a private internal method of `PostgresWorkflowDispatchOutboxRepository`.
- Unify dbt materialization run startup logic in `DbtProjectApplicationService::start_materialization` to eliminate route/mcp duplication.

**Non-Goals:**
- Altering the database schema or `workflow_dispatch_outbox` table definition.
- Changing `WorkflowDispatchEnvelope`, `DurableTaskKind`, or Temporal workflow input/contract structures.
- Changing HTTP or MCP endpoint schemas, routes, or responses.

## Decisions

### Decision 1: Application-Level Outbox Enqueue via Existing Port Trait
- *Choice*: Application services inject `Option<Arc<dyn WorkflowDispatchOutboxRepository>>` and call `outbox.enqueue(&envelope)`.
- *Rationale*: Follows DDD principles where application services coordinate multiple repositories/aggregates. Preserves testability with `MockWorkflowDispatchOutboxRepository`.
- *Alternatives considered*:
  - *Keep outbox in repository with dynamic trait injection*: Still violates single-responsibility and leaks outbox concerns into entity repositories.
  - *Publish domain events via an event bus*: Over-engineered for the current monolithic Axum architecture.

### Decision 2: Encapsulate `enqueue_conn`
- *Choice*: Keep `enqueue_conn` private to `task_dispatch.rs` so external callers cannot bypass the repository port interface.
- *Rationale*: Eliminates coupling to the concrete Postgres adapter.

### Decision 3: Consolidate Dbt Materialization Start Use Case
- *Choice*: Add `start_materialization(workspace_id, project_id, model_id) -> Result<DbtMaterializationRun, String>` to `DbtProjectApplicationService`.
- *Rationale*: Both `routes/dbt.rs` and `mcp/tools/dbt.rs` duplicate model verification, active materialization checks, run record creation, outbox enqueuing, and Temporal workflow launching. Moving this to `DbtProjectApplicationService` adheres to DDD and eliminates route-level duplication.

## Risks / Trade-offs

- **[Risk] Outbox insertion failure after job row insertion**:
  - *Mitigation*: If `outbox.enqueue(&envelope)` fails, the application service calls `job_repo.fail_*(job_id, error)` to mark the job as failed and returns an error to the caller, preventing silent orphan jobs. Furthermore, many flows also attempt direct Temporal execution, with outbox serving as durable fallback.
- **[Risk] Multiple callers of job repository creation**:
  - *Mitigation*: Audited all callers of the 6 creation methods; all are controlled within application services and import managers.

## Migration Plan

Internal refactor only. No database migrations, data migrations, or rolling upgrade concerns. Verification is done via unit tests and Python architecture boundary verifiers.
