## 1. Boundary Foundations

- [ ] 1.1 Add characterization tests for the current workflow activity inputs, outputs, retries, and terminal-state transitions; verify `python3 apps/api/tests/verify_temporal_workflows.py` passes before moving orchestration.
- [ ] 1.2 Extend the application task boundary with a generic cancellation waiter and implement the centralized Temporal task-context adapter; verify unit tests cover heartbeat, already-cancelled, and cancellation-wait behavior without importing Temporal into `application/`.
- [ ] 1.3 Introduce a testable workload-limiter boundary for external Raw imports, repository work, and query work; verify fake-limit tests preserve one shared external-import permit, one repository permit, and two query permits.
- [ ] 1.4 Strengthen Rust and Python architecture-boundary checks so activity implementations cannot retain direct repository, engine, importer, storage, telemetry, or trait-object port dependencies outside the centralized task-context adapter; verify `cargo test --manifest-path apps/api/Cargo.toml --lib architecture_tests` and `python3 apps/api/tests/verify_architecture_boundaries.py` pass.

## 2. Query Execution Runner

- [ ] 2.1 Create `QueryExecutionRunnerService` with injected execution repository, query engine, task context, and workload limiter; verify fake-port unit tests cover completed-job recovery, running transition, successful typed result persistence, engine failure, cancellation, and historical pruning.
- [ ] 2.2 Migrate the query activity to adapt Temporal context and delegate to `QueryExecutionRunnerService` while preserving `QueryExecutionOutput`; verify query cancellation and 1,000-row truncation tests pass with unchanged workflow payloads and retry options.

## 3. Dataset Reconciliation Runner

- [ ] 3.1 Create `DatasetReconciliationService` with injected dataset-job, dataset, and Lake repositories plus task context and workload limiter; verify fake-port unit tests cover idempotent recovery, CREATE, UPDATE, DELETE, missing Lake tables, cancellation, and terminal failure recording.
- [ ] 3.2 Migrate the dataset reconciliation activity to delegate to `DatasetReconciliationService` while preserving `DatasetReconciliationOutput`; verify the existing dataset API behavior and workflow registration remain unchanged.

## 4. dbt Materialization Lifecycle

- [ ] 4.1 Create `DbtMaterializationService` to own run preparation and failure finalization while composing the existing Lake-promotion service; verify fake-port unit tests cover queued start, completed/non-startable runs, cancellation, model lookup, runner-request construction, and cancelled-run failure protection.
- [ ] 4.2 Migrate dbt prepare, promote, and fail activities to the lifecycle service without changing Python runner payloads, activity names, queues, or retry policies; verify `python3 apps/api/tests/verify_dbt_api_contract.py` and `python3 apps/api/tests/verify_dbt_migrations.py` pass.

## 5. External Raw Import Runners

- [ ] 5.1 Create `KaggleRawImportService` around the existing provider import port and Raw job repository; verify fake-port unit tests cover cancellation, provider failure, imported-file result construction, job-not-found handling, and shared workload capacity.
- [ ] 5.2 Create `GoogleDriveRawImportService` with equivalent lifecycle ownership and source-specific job handling; verify fake-port unit tests cover the same paths and confirm the shared external-import limiter is used rather than a Kaggle-named field.
- [ ] 5.3 Migrate Kaggle and Google Drive activities to the new services while preserving durable output payloads and activity retry behavior; verify `python3 apps/api/tests/verify_temporal_workflows.py` passes.
- [ ] 5.4 Narrow the Kaggle infrastructure adapter to provider retrieval/progress behavior and move job lifecycle, Raw registration, object upload, cleanup, and compensation into the Kaggle application service; verify source-specific failure and cleanup tests preserve Raw metadata and durable job state.
- [ ] 5.5 Narrow the Google Drive infrastructure adapter using the same boundary while retaining Drive credentials and provider behavior in infrastructure; verify source-specific failure, progress, archive, cleanup, and Raw registration tests pass.

## 6. Composition and Compatibility Verification

- [ ] 6.1 Replace direct ports and semaphores in `JobActivities` with focused application services, and group concrete adapter construction by service in `apps/api/src/bin/worker.rs`; verify activity structs expose no direct port fields and all registered activity method signatures remain unchanged.
- [ ] 6.2 Remove obsolete activity orchestration helpers only after their service replacements are covered; verify `cargo test --manifest-path apps/api/Cargo.toml --lib` passes.
- [ ] 6.3 Run `cargo test --manifest-path apps/api/Cargo.toml --all-targets`, `python3 apps/api/tests/verify_architecture_boundaries.py`, `python3 apps/api/tests/verify_temporal_workflows.py`, `python3 apps/api/tests/verify_dbt_api_contract.py`, and `python3 apps/api/tests/verify_dbt_migrations.py`; verify all pass or document unavailable integration prerequisites.
- [ ] 6.4 Confirm no HTTP/OpenAPI, MCP, migration, persisted JSON, Temporal identifier, queue, retry, storage-layout, or browser changes were introduced; verify a review of `docs/openapi.yaml`, MCP declarations, migrations, and relevant API tests finds no contract delta.
