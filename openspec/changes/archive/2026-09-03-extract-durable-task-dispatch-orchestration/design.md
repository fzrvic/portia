## Context

See proposal.md - Why.

## Goals / Non-Goals

**Goals:**
- Provide `WorkflowDispatchEnvelope::from_command<C: serde::Serialize>(task_kind: DurableTaskKind, task_id: Uuid, workspace_id: Uuid, workflow_id: impl Into<String>, command: &C) -> Result<Self, String>` in `ports/task_dispatch.rs` (or `domain/tasks/`).
- Standardize envelope metadata defaults (`status: Pending`, `attempt: 0`, timestamps).
- Eliminate all untyped `serde_json::json!({ ... })` dictionary allocations for dispatch envelopes across `dataset_job.rs`, `dbt_materialization.rs`, `google_drive_job.rs`, `lake_job.rs`, `raw_job.rs`, and `workspace_lake_refresh.rs`.
- Ensure each repository method uses the validated domain command struct (`DatasetReconciliationCommand`, `DbtMaterializationCommand`, `GoogleDriveRawImportCommand`, `LakeIngestionCommand`, `KaggleRawImportCommand`, `WorkspaceLakeRefreshCommand`).

**Non-Goals:**
- Modifying the `workflow_dispatch_outbox` PostgreSQL table schema or poll/lease mechanics.
- Altering the worker execution logic or Temporal activity schemas.

## Decisions

### Decision 1: Generic Typed Command Serialization
- `WorkflowDispatchEnvelope::from_command` takes a generic reference `&C` implementing `serde::Serialize`.
- Serializing through the domain command ensures payload keys are strictly defined by the domain command struct definitions rather than ad-hoc string keys in repository files.

### Decision 2: Preservation of In-Transaction Outbox Atomicity
- Repositories continue calling `PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &dispatch_envelope)` within their local SQL transaction to guarantee atomic job creation and outbox enqueuing.

## Risks / Trade-offs

- [Risk] Mismatched JSON field names if domain command struct tags differ from existing payload schemas.
  → *Mitigation*: The domain command structs were already designed to match existing JSON schemas exactly. Tests will verify round-trip serialization.

## Migration Plan

1. Implement `WorkflowDispatchEnvelope::from_command` in `ports/task_dispatch.rs`.
2. Refactor the 6 job repository adapters to use the domain commands and `from_command`.
3. Run unit tests, architecture tests, and temporal workflow contract verifiers.
