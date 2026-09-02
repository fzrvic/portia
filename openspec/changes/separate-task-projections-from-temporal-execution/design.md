## Context

See `proposal.md` for motivation and the durable-workflows and protocol-interfaces delta specs for required behavior.

Each durable operation currently has a bounded-context PostgreSQL record containing both its submitted configuration and its product-facing lifecycle. Most Temporal workflows schedule one application activity, and most activity inputs contain only a job UUID; application services therefore start by loading and mutating the job record. This gives activity retry recovery a durable anchor, but it makes the job repository an implicit execution-command store even when the complete command is already present in workflow input.

HTTP routes and MCP tasks read these records directly. PostgreSQL also supplies workspace ownership, foreign-key integrity, long-term retention, progress, and references to committed Raw assets, Lake tables, query results, environment revisions, and dbt artifacts. Temporal supplies durable scheduling, retries, heartbeat timeouts, cancellation, and execution history. Neither system can atomically commit a PostgreSQL row and a Temporal workflow start.

The migration must preserve in-flight histories serialized with the existing workflow and activity payloads. It must also preserve exact workflow/activity names and queues, including the external Python dbt runner contract.

## Goals / Non-Goals

**Goals:**

- Give Temporal a self-contained, immutable command for every newly dispatched execution while keeping command types application-owned and directly unit-testable.
- Treat PostgreSQL job records as product-facing task projections rather than sources of Temporal retry/attempt state.
- Make task acceptance and Temporal dispatch retryable across the PostgreSQL/Temporal transaction boundary.
- Centralize task-kind-to-workflow-ID mapping and reuse it for launch, cancellation, reconciliation, HTTP, and MCP.
- Preserve bounded-context invariants, idempotent side effects, compensation, progress, authorization, historical reads, and existing serialized API behavior.
- Permit old workflows and old job rows to complete or remain readable throughout an additive rollout.

**Non-Goals:**

- Remove the existing job tables, collapse all bounded-context data into a generic JSON task table, or use Temporal Visibility as the application read model.
- Persist Temporal activity attempts, retry counters, stack traces, or complete histories in PostgreSQL.
- Change domain outcomes, data-plane layouts, provider behavior, concurrency limits, workflow/activity identifiers, queues, retry budgets, or client-facing status enums.
- Add credentials or provider secrets to workflow payloads.
- Redesign MCP's protocol-level task manager, HTTP routes, OpenAPI response schemas, or the browser UI.

## Decisions

### 1. Split durable task data into an execution command and a task projection

Each bounded context will define a typed application command containing all immutable values needed to execute newly accepted work. Examples include `KaggleRawImportCommand`, `GoogleDriveRawImportCommand`, `LakeIngestionCommand`, `DatasetReconciliationCommand`, `QueryExecutionCommand`, `WorkspaceLakeRefreshCommand`, and `DbtMaterializationCommand`. These types belong with their application use cases, not in `domain/`, because they coordinate repositories and external integrations rather than model provider-neutral domain invariants.

The Temporal workflow input durably carries the command. A new activity path passes it to the application service directly. The PostgreSQL projection continues to carry the fields required by existing HTTP/MCP DTOs, workspace authorization, progress, result references, stable timestamps, and compatibility reads, but the activity does not reread it merely to reconstruct the execution command.

For reliable dispatch, the command may exist transiently in a PostgreSQL outbox before Temporal accepts it. After successful dispatch, Temporal history is authoritative for the execution copy; the projection remains authoritative for product reads. This deliberate overlap bridges a non-transactional boundary without creating two mutable command owners.

Using Temporal alone was rejected because workflow histories expire, Visibility is eventually consistent, and application reads require relational authorization and retained result references. Keeping the current job record as the activity's command source was rejected because it leaves execution ownership ambiguous and prevents a self-contained workflow replay/retry path.

### 2. Preserve bounded-context projections and narrow their ports

The existing tables remain physically separate because their meaningful fields and relationships differ. Repository interfaces will be renamed or split by responsibility where useful:

```text
application/
  durable_tasks/
    identity.rs              # DurableTaskId, DurableTaskKind, workflow-ID policy
    dispatch.rs              # dispatch envelope/service and acceptance semantics
    cancellation.rs          # authorized cancellation coordination
    reconciliation.rs        # active projection versus workflow close-state repair
  ports/
    task_dispatch.rs         # durable outbox and dispatcher lease contract
    task_projection.rs       # shared lifecycle transition vocabulary
  raw_import/
    kaggle.rs                # KaggleRawImportCommand and execution service
    google_drive.rs          # GoogleDriveRawImportCommand and execution service
  lake_ingestion.rs          # LakeIngestionCommand and execution service
  dataset_reconciliation.rs  # DatasetReconciliationCommand and execution service
  query_execution_runner.rs  # QueryExecutionCommand and execution service
  workspace_lake_refresh.rs  # WorkspaceLakeRefreshCommand and execution service
  dbt_materialization.rs     # DbtMaterializationCommand and execution service

infrastructure/
  postgres/
    workflow_dispatch_outbox.rs  # transactional enqueue, lease, acknowledge, retry
    *_job.rs                     # existing tables adapted as task projections
  temporal/
    client.rs                    # starts/cancels by typed identity
    workflow_status.rs           # exact-ID describe adapter for reconciliation

workflows/
  inputs.rs                  # compatibility envelopes only, if sharing is useful
  <existing workflow>.rs     # durable command to existing activity name
  activities/<existing>.rs  # legacy/new payload translation to application service
```

`TaskProjection` is a small lifecycle vocabulary, not a universal repository that erases Raw, Lake, Dataset, Query Execution, Environment, or dbt result types. Context-specific ports retain progress and typed result operations. Dependencies continue to point from infrastructure and Temporal adapters toward application ports and services.

A single generic `jobs(JSONB)` table was rejected because it would weaken foreign keys, workspace queries, typed result references, and bounded-context terminology. Leaving all current create/start/complete methods combined was rejected because callers could continue treating projections as execution configuration stores.

### 3. Accept the projection and dispatch request in one PostgreSQL transaction

Submission will atomically create the context-specific task projection and a `workflow_dispatch_outbox` record containing task kind, task UUID, deterministic workflow ID, payload schema version, serialized typed command, availability time, attempt metadata, and dispatch status. Infrastructure performs serialization at the adapter boundary; application services construct typed values.

A dispatcher leases ready records using bounded batches and PostgreSQL row locking, starts the workflow, and acknowledges the record. A repeated start that reports the deterministic workflow already exists is treated as successful dispatch when the identity and workflow type agree. If Temporal accepted the start but the acknowledgement transaction failed, the next lease safely repeats the start and then acknowledges it.

Retryable transport or throttling failures retain the queued projection and reschedule the outbox record with bounded backoff. Non-retryable payload or identity failures mark the projection `FAILED` with a stable client-safe error and retain diagnostic telemetry. Dispatch age and repeated failures are monitored so accepted tasks cannot remain silently queued.

Starting Temporal synchronously and then inserting PostgreSQL state was rejected because a successful workflow could become unauthorized or undiscoverable if the database write failed. The current insert-then-start sequence was rejected as the final design because process interruption can strand queued rows without an automatic retry source. Temporal-first acceptance without a projection was rejected because immediate workspace-scoped reads would race projection creation.

### 4. Centralize task and workflow identity as an application policy

`DurableTaskKind` enumerates the supported operation families and owns the stable mapping from task UUID to the existing workflow ID prefixes:

```text
KaggleRawImport       --> kaggle-import-<uuid>
GoogleDriveRawImport --> google-drive-import-<uuid>
LakeIngestion        --> lake-import-<uuid>
DatasetReconciliation--> dataset-reconciliation-<uuid>
QueryExecution       --> query-execution-<uuid>
WorkspaceLakeRefresh--> workspace-lake-refresh-<uuid>
DbtMaterialization   --> dbt-materialization-<uuid>
```

Temporal launchers accept the typed identity rather than formatting strings independently. HTTP and MCP cancellation call one application cancellation service, which first resolves the workspace-scoped projection, derives the exact workflow ID, requests Temporal cancellation, and applies a guarded product-state transition. A terminal `COMPLETED` or `FAILED` outcome is never overwritten by a racing cancellation.

Keeping prefix formatting in individual routes, MCP handlers, launchers, and dispatchers was rejected because those copies have already diverged. Persisting an arbitrary caller-supplied workflow ID as authoritative was rejected because it permits invalid task-kind mappings and complicates authorization.

### 5. Use versioned compatibility envelopes without renaming durable handlers

Existing workflow run inputs and activity inputs must remain decodable during rollout. Additive optional command fields and explicit payload versions will distinguish newly dispatched commands from legacy identifier-only payloads. Activity compatibility envelopes accept both the historical UUID payload and the new typed-command payload under the existing activity name.

For a legacy payload, the adapter invokes a legacy application entry point that loads configuration from the existing job repository. For a new payload, it invokes the command-based entry point and uses the repository only as a projection/idempotency boundary. Compatibility branches remain until no pre-deployment execution can be active, based on the maximum workflow duration plus an operational safety window; removing them requires a later explicit change.

Renaming workflows or activities to obtain clean payload types was rejected because those identifiers are compatibility contracts. An immediate decoder replacement was rejected because replay or activity redelivery could fail for histories containing the old serialized shape.

### 6. Keep business idempotency outside Temporal history

Temporal may redeliver an activity after a worker loses acknowledgement, so domain side effects remain independently idempotent. Application services use deterministic task-derived operation keys or inspect committed domain records before creating Raw assets, Lake tables, datasets, environment revisions, query results, or dbt promotions. Projection transitions use compare-and-set semantics and allow terminal completion recovery without repeating committed work.

Progress remains a product projection concern. External import progress writes bounded updates to the appropriate projection while Temporal heartbeats carry liveness and resumability details; neither is treated as a substitute for the other. Cancellation and failure handlers preserve the existing cleanup and compensation order across PostgreSQL, object storage, DuckLake catalogs, environment files, and dbt artifacts.

Relying on Temporal workflow completion as proof that every external side effect happened exactly once was rejected because activity execution and external stores do not share a transaction. Storing large results in workflow history was rejected; workflows carry identifiers and compact summaries while stable payloads stay in their established stores.

### 7. Reconcile exceptional workflow closure back into active projections

Application activities continue to record normal success and handled failure. A focused reconciliation service repairs projections left active by workflow timeout, cancellation, worker loss around terminal projection writes, or deployment interruption. It scans only PostgreSQL's active projections, derives exact workflow IDs, and performs authoritative single-execution descriptions rather than listing through Temporal Visibility.

The reconciler maps closed workflow outcomes into guarded projection transitions and leaves domain compensation to the relevant application service. Missing Temporal histories are not interpreted automatically as failure: the service records an operational alert and applies the configured recovery policy because retention expiry, namespace loss, and never-dispatched work have different meanings. Outbox state distinguishes never-dispatched tasks.

Making API/MCP reads query live workflow state was rejected because it couples product availability and historical reads to Temporal and produces different retention semantics. Polling Temporal Visibility for every client read was rejected because it is eventually consistent and intended for operational discovery.

### 8. Preserve HTTP, OpenAPI, MCP, and browser contracts

HTTP handlers continue reading application services backed by PostgreSQL projections and serializing the current records. No OpenAPI schema change is planned. The browser continues polling the same routes and presenting the same status values.

MCP task workers continue polling the same application-level task lookup behavior, but they no longer format workflow IDs locally. The MCP cancellation adapter delegates to the shared cancellation service. Tool/resource schemas, authentication, host/origin protection, Streamable HTTP modes, task TTLs, and the 55-second query fallback remain unchanged.

Contract tests must prove that implementation records and compatibility envelopes serialize to the established public shapes. Intentional protocol differences remain at the adapters; task lifecycle decisions are shared.

### 9. Make security, retention, and observability explicit

Workflow and outbox commands contain only identifiers, validated user input, stable locations, and provider metadata already authorized at submission. They never contain Google, Kaggle, database, object-storage, or MCP credentials. Deployments requiring confidentiality for SQL text, file identifiers, or metadata must use the configured Temporal payload encryption/codec policy; logs emit task identity and kind rather than full payloads.

PostgreSQL backup and disaster-recovery procedures continue covering task projections and pending dispatch records. Temporal backup/retention remains responsible for execution histories, but loss or expiry of a closed history does not erase the product record. Metrics and structured logs cover outbox depth/age, dispatch retries, identity conflicts, projection transition conflicts, reconciliation repairs, cancellation races, and legacy compatibility usage.

## Risks / Trade-offs

- **[The outbox briefly duplicates command payloads]** → Treat it as a versioned dispatch envelope, restrict access, redact logs, optionally clear non-audit payload fields after acknowledged dispatch, and document Temporal as execution owner after acceptance.
- **[Old histories cannot decode new workflow or activity inputs]** → Use additive/versioned compatibility envelopes, retain existing identifiers, test historical payload fixtures, and remove compatibility only in a later change.
- **[A generic task abstraction erases bounded-context meaning]** → Share only identity, dispatch, cancellation, and lifecycle transitions; retain context-specific commands, projections, result types, repositories, and services.
- **[Projection and workflow terminal states race]** → Use guarded terminal transitions, deterministic operation keys, and reconciliation; never replace one terminal result with another based on a stale observation.
- **[Outbox or reconciliation increases database and Temporal load]** → Lease bounded batches, use indexed active/pending queries, apply backoff and jitter, use exact-ID workflow descriptions, and expose lag metrics.
- **[A workflow closes before a projection update is durable]** → Recover the committed domain result idempotently and let the reconciliation service repair the projection without replaying external side effects.
- **[Cancellation stops an activity before it records product state]** → Record a guarded cancellation request through the application service and reconcile final workflow closure; preserve `COMPLETED` if completion won the race.
- **[Payloads expose sensitive input through Temporal history]** → Exclude secrets, enforce payload-size checks, use payload encryption where required, and retain large results only in established PostgreSQL or object-storage locations.
- **[Rollback encounters workflows carrying new commands]** → Deploy backward-compatible decoders and command-capable services before enabling new dispatch; rollback disables new outbox dispatch while retaining code that can finish already-started new envelopes.

## Migration Plan

1. Add characterization tests for existing workflow/activity payloads, task DTOs, lifecycle transitions, cancellation races, workflow-ID prefixes, and idempotent completed-job recovery.
2. Introduce application command and typed identity types, compatibility envelopes, and fake-backed unit tests without changing submission behavior.
3. Add the forward-only dispatch-outbox migration, PostgreSQL adapter, leasing/acknowledgement tests, metrics, and disaster-recovery coverage. Keep every existing job table and serialized record intact.
4. Add the dispatcher and shared cancellation/reconciliation services behind explicit ports. Initially run them in observation or compatibility mode while direct launch remains enabled only where duplicate start is proven safe.
5. Migrate one bounded context at a time: Query Execution, Dataset reconciliation, Lake ingestion, workspace Lake refresh, Kaggle and Google Drive Raw imports, then dbt materialization. For each, atomically enqueue the typed command with its projection, enable outbox launch, pass the command through the unchanged workflow/activity identifiers, and verify rollback before continuing.
6. Switch HTTP and MCP composition to shared task lookup and cancellation services while preserving all public schemas and protocol-specific errors. Verify exact workflow IDs for every task kind.
7. Enable projection reconciliation, alert on stuck outbox/projection records, and observe legacy-path usage for at least the maximum workflow duration plus the operational safety window.
8. Stop direct workflow launch from request paths after all task kinds use the outbox. Retain compatibility readers, job tables, and legacy activity decoding.

Rollback disables leasing of newly queued outbox records, restores the prior direct launcher for task kinds that have not yet crossed the acceptance boundary, and leaves projections and outbox commands intact for replay. Command-capable workers remain deployed until all new-envelope workflows finish. No job table or historical row is dropped, and workflow IDs remain unchanged throughout rollback.
