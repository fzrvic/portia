## Why

The isolated Python dbt runner has useful functional helpers, but its central execution function constructs and coordinates S3, DuckDB, filesystem, subprocess, and artifact-publishing dependencies procedurally. Extracting a focused executor with Protocol-defined collaborators will make orchestration and failure ordering directly unit-testable while preserving the runner's security and durability boundaries.

## What Changes

- Introduce a `DbtRunExecutor` that coordinates revision hydration, worktree preparation, Lake input staging, dbt execution, artifact validation, and artifact publication.
- Define small Python `Protocol` contracts for the executor's external collaborators and provide concrete S3, DuckDB, subprocess, and temporary-worktree adapters.
- Keep validation, rendering, resource-limit parsing, redaction, and other deterministic transformations as functions rather than wrapping them in stateful objects.
- Reduce the Temporal activity worker to protocol-boundary concerns: request decoding, heartbeat and cancellation lifecycle, metrics, logging, error translation, and executor invocation.
- Add fake-based orchestration unit tests covering stage ordering, failures, cancellation, publication gating, and cleanup while retaining focused tests for the existing pure functions and integration paths.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. This is an internal architecture and testability refactor; observable dbt materialization requirements remain unchanged.

## Impact

- Affected bounded context: dbt transformation, limited to the isolated Python execution worker.
- Primary code impact: `apps/dbt-runner/`, especially `app.py`, `temporal_worker.py`, infrastructure helper modules, and `tests/test_app.py`; focused new modules and test files may be added along cohesive responsibility boundaries.
- The `learnsql.dbt.execute` Temporal activity name, `learnsql-dbt-runner` task queue, request/result serialization, retry and heartbeat behavior, cancellation semantics, artifact keys, storage layout, security redaction, resource limits, and Rust ownership of run state and Lake promotion remain unchanged.
- HTTP routes, OpenAPI, MCP resources/tools, PostgreSQL persistence and migrations, Rust domain/application code, and browser UI are unaffected.
- No destructive operation, data migration, new external dependency, deployment sequencing, or operator action is required. Rollback is a runner-image rollback because persisted and wire formats do not change.
