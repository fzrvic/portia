## Context

See `proposal.md` for motivation. `JobActivities` is the single Temporal registration host, but it currently receives direct application ports for repositories, engines, importers, and storage. Five activity modules therefore execute business workflows themselves. Lake ingestion, workspace Lake refresh, and dbt Lake promotion already demonstrate the intended alternative: a thin Temporal adapter creates an application-owned task context and invokes a focused service.

The refactor must preserve durable workflow and activity names, input/output payloads, queue routing, retry and heartbeat options, terminal state semantics, HTTP/OpenAPI and MCP contracts, persistence, storage, telemetry, and the browser experience. The worker remains the infrastructure composition root; no database migration or dependency is required.

## Goals / Non-Goals

**Goals:**

- Make every `JobActivities` operation a Temporal translation boundary rather than a second application layer.
- Place use-case sequencing, idempotent recovery, lifecycle transitions, cancellation, cleanup, compensation, and telemetry in application services with explicit port dependencies.
- Keep service inputs and outputs typed, independent of Temporal SDK values, and directly unit-testable with fake ports.
- Make the shared external-import concurrency rule explicit and reusable.
- Enforce the intended activity boundary through architecture verification.

**Non-Goals:**

- Alter what a query, dataset change, dbt run, Kaggle import, or Google Drive import does or returns.
- Consolidate user-visible Raw source types, change database schemas, replace Temporal, or merge DuckDB/SQLite infrastructure.
- Rename durable workflow/activity identifiers, change retry budgets, or change the external Python dbt runner contract.
- Move domain rules into Temporal activities, infrastructure adapters, or delivery handlers.

## Decisions

### 1. Activities invoke services through one narrow adapter pattern

Each activity will acquire its configured workload capacity, adapt `ActivityContext` to the application-owned task/cancellation context, invoke exactly one application service, map a typed application result into the existing workflow output, and convert the returned error into `ActivityError`. Activity modules will not hold repositories, engines, importers, storage clients, telemetry recorders, or lifecycle logic.

The existing duplicate Temporal task-context adapters will be consolidated into a small workflow-adapter module. It remains the sole allowed activity-layer reference to the task-context port because translating Temporal cancellation and heartbeats is the adapter's responsibility.

Keeping the current direct port fields and merely moving helper functions was rejected: it would preserve the second orchestration layer and weak test seam. Moving Temporal SDK types into application services was rejected because it reverses the dependency direction.

### 2. Add focused execution services rather than expanding delivery-facing services

The target application modules are:

```text
application/
  query_execution.rs          # submission/read APIs remain here
  query_execution_runner.rs   # durable execution lifecycle
  dataset.rs                  # create/update/delete command submission remains here
  dataset_reconciliation.rs   # durable dataset command application
  dbt_materialization.rs      # prepare/fail facade over run lifecycle and promotion
  raw_import/
    kaggle.rs                 # durable Kaggle Raw import lifecycle
    google_drive.rs           # durable Drive Raw import lifecycle
  workload_limiter.rs         # optional application-facing shared capacity boundary
```

`QueryExecutionRunnerService` owns recovery of completed executions, running-state transition, engine invocation, cancellation, typed result persistence, failure recording, and historical pruning. `DatasetReconciliationService` owns reconciliation-job recovery, Lake membership validation, dataset create/update/delete, and terminal status recording. `DbtMaterializationService` owns prepare and failure handling and composes the existing `DbtLakePromotionService` for promotion.

Kaggle and Drive start as separate services because their job records, source metadata, credentials, and provider failures differ. Their shared Raw import lifecycle can be factored later only when an abstraction preserves these source-specific distinctions.

One broad `JobService` was rejected because it would re-create the current mixed bounded context. Adding durable execution methods to the existing query and dataset command services was rejected because it would mix client-facing command/query operations with worker-side lifecycle orchestration.

### 3. Application services own ports and stable lifecycle decisions

Service constructors receive only the ports required by their use case. The worker constructs concrete PostgreSQL, storage, SQL-engine, provider, telemetry, and locking adapters, then injects them into services. `JobActivities` receives those services instead of the underlying ports.

The services retain current idempotency and terminal-state behavior: completed jobs return their durable output; cancelled states are not overwritten by later failure handling; failed partial work records the current failure semantics; and best-effort cleanup remains best effort where it is today. Workflow payload structs stay in `workflows/` for Temporal serialization, while application result structs stay in `application/` and are mapped at the adapter boundary.

This avoids placing `serde_json` deserialization, status-string branching, or physical cleanup decisions in Temporal modules. It also avoids making the Temporal workflow itself own port calls, which would be non-deterministic and untestable in the workflow runtime.

### 4. Generalize task cancellation for query execution

The current query activity creates a Temporal-specific `QueryCancellation` implementation solely to pass cancellation into the SQL engine. Extend the application-owned task boundary so a service can obtain a cancellation waiter without receiving `ActivityContext`; then make the query engine port consume that generic application cancellation abstraction.

The Temporal adapter will implement that abstraction, while non-Temporal tests use an immediate or never-cancelled fake. This preserves timely engine interruption while removing the final Temporal-specific port construction from the query activity.

Passing `ActivityContext` directly into `QueryExecutionRunnerService` was rejected because it couples application code to Temporal. Polling the repository for cancellation instead was rejected because it changes cancellation latency and fails to reflect Temporal activity cancellation.

### 5. Make workload capacity an explicit dependency outside activities

Replace `kaggle_slots`, `repository_slots`, and `query_slots` on `JobActivities` with an application-facing workload limiter injected into the services that need it, or with equivalent worker-level activity capacity where it exactly preserves the existing limits. The shared limit used by Kaggle and Google Drive will be named for external Raw imports rather than Kaggle.

The limiter's implementation may use Tokio semaphores in the composition/infrastructure layer, but application services see a small testable boundary. This makes capacity a policy with tests rather than an incidental field on the Temporal registration host.

Leaving semaphores in `JobActivities` was rejected because the activity would still coordinate execution policy instead of only adapting Temporal. Moving all limits into a single global worker limit was rejected because it could change the current per-workload concurrency behavior.

### 6. Narrow external import adapters in two safe steps

First, introduce Kaggle and Drive application services that own activity-facing job execution and output construction while delegating the existing provider import operation through ports. This removes direct ports from activities without changing provider behavior.

Second, narrow the current infrastructure import managers, which presently combine provider download, PostgreSQL job mutation, Raw registration, local staging, object upload, and cleanup. Provider adapters should expose provider-specific retrieval/progress behavior; application services should coordinate job state, Raw repository registration, storage lifecycle, and compensation through ports. The exact staged-file handle remains an application-port value, not a domain object.

Attempting to create one generic remote-import port immediately was rejected: a byte-stream abstraction would be unsafe for configured GiB-sized imports, while a generic metadata shape would erase meaningful source differences.

### 7. Enforce the boundary with targeted architecture tests

Extend the existing architecture tests to assert that activity implementation modules do not import application ports or declare direct trait-object port dependencies, with a documented exception for the centralized Temporal task-context adapter. Add service-level tests with fake ports for every moved sequence; retain workflow registration and retry-option tests to prove that Temporal compatibility remains intact.

String-only source checks are intentionally limited, so the test should target concrete forbidden imports and `JobActivities` field shape rather than attempt full Rust semantic analysis. The existing independent Python boundary verifier should be updated if it encodes the old activity structure.

## Risks / Trade-offs

- **[A service extraction changes a terminal lifecycle edge case]** → Characterize current completed, failed, cancelled, and retry behavior with fake-port tests before simplifying each activity; preserve workflow payloads and repository calls in the same order unless a separately approved behavior change says otherwise.
- **[Cancellation loses prompt SQL-engine interruption]** → Generalize the cancellation waiter first and test that the runner passes it to the engine before removing the Temporal-specific query wrapper.
- **[Refactoring import managers expands scope or loses cleanup]** → Deliver the activity-to-service wrapper first, then narrow provider adapters in a separately testable second step with source-specific failure and cleanup tests.
- **[Concurrency throughput changes]** → Model current limits explicitly, add contention tests, and preserve the shared external-import and separate repository/query capacity classes.
- **[Worker construction becomes unwieldy]** → Keep concrete adapter construction in `bin/worker.rs`, group it by application service, and introduce small service factories only if they reduce repeated wiring without hiding dependencies.
- **[Static architecture checks are too brittle]** → Permit the single task-context adapter explicitly and assert meaningful structural properties rather than broad text exclusions.
- **[Temporal replay or external runner compatibility is disrupted]** → Do not rename registered activities, workflows, queues, request/result structs, or retry options; run the existing Temporal workflow verifier and dbt contract checks after each extraction.

## Migration Plan

1. Add characterization tests and the strengthened activity-boundary checks while the current activities remain behaviorally unchanged.
2. Introduce the shared Temporal task-context/cancellation adapter and workload-limiter boundary with no activity migration yet.
3. Extract `QueryExecutionRunnerService`, migrate its activity, and verify query cancellation, result truncation, history pruning, and retry recovery.
4. Extract `DatasetReconciliationService`, migrate its activity, and verify create/update/delete, missing Lake tables, job recovery, and terminal failure handling.
5. Extract `DbtMaterializationService` prepare/fail operations while retaining `DbtLakePromotionService`; verify runner request construction, cancellation, failure recording, and promotion rollback behavior.
6. Extract Kaggle and Google Drive activity services, preserve their shared capacity policy, and verify result counts, source metadata, job recovery, and cleanup. Narrow the infrastructure import managers only after the service wrappers are stable.
7. Replace the remaining `JobActivities` port fields with services, group worker wiring by service, run the full architecture and workflow verification suite, and remove obsolete activity helpers.

There is no deployment migration. Each step is independently revertible by restoring the prior activity implementation while retaining its stable Temporal registration and durable database records. If a failure is discovered after deployment, revert the affected service/activity pair without rolling back any migrations or changing stored job data.
