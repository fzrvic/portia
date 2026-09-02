## Why

Temporal activities currently contain application-level sequencing and direct repository, engine, and import-port dependencies. This duplicates business orchestration outside the application layer, enlarges the worker composition root, and makes lifecycle, cancellation, compensation, and idempotency behavior harder to unit test independently of Temporal.

## What Changes

- Reduce Temporal activities to transport adapters: translate `ActivityContext` into the application-owned task context, invoke one focused application service, map its result to the stable activity payload, and translate errors.
- Extract focused application services for query execution, dataset reconciliation, dbt materialization lifecycle, Kaggle Raw import, and Google Drive Raw import.
- Keep the existing Lake ingestion, workspace Lake refresh, and dbt Lake-promotion services as the established activity-delegation pattern.
- Move direct port coordination, job lifecycle transitions, idempotency recovery, cancellation handling, result construction, cleanup, and compensation into the relevant application service.
- Rework `JobActivities` and worker wiring so the activity host receives application services rather than repository, engine, importer, storage, or telemetry ports.
- Define an explicit shared external-import concurrency policy, replacing the misleading `kaggle_slots` use for both Kaggle and Google Drive work.
- Strengthen architecture verification to prevent activities from regaining direct application-port dependencies, except for the minimal task-context translation boundary.

This is a behavior-preserving refactor. Existing workflow and activity names, Temporal queues and retry policies, job and execution lifecycle semantics, HTTP/OpenAPI responses, MCP behavior, persisted JSON, migrations, storage layout, observability, and browser behavior remain unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. This change intentionally preserves existing behavior and therefore does not modify the main capability specifications.

## Impact

- Affected Rust areas: `apps/api/src/workflows/activities/`, `apps/api/src/application/`, `apps/api/src/application/ports/`, `apps/api/src/bin/worker.rs`, and architecture tests.
- The likely new application services are `QueryExecutionRunnerService`, `DatasetReconciliationService`, `DbtMaterializationService`, `KaggleRawImportService`, and `GoogleDriveRawImportService`.
- Infrastructure import managers may be narrowed so provider adapters retrieve provider-specific data while application services own durable job state, Raw registration, cleanup, and compensation.
- No HTTP route, OpenAPI, MCP tool/resource, database schema, migration, external dependency, Temporal identifier, queue, retry policy, or client-visible response change is planned.
- Rollout is incremental by workflow. Each extracted service must preserve the current activity input/output contract and be covered by fake-port unit tests plus existing architecture and workflow verifiers before its activity is simplified.
