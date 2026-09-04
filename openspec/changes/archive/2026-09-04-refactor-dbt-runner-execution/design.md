## Context

See [proposal.md](proposal.md). The Python runner is an isolated Temporal activity worker: Rust prepares immutable execution input and retains ownership of materialization state, Lake promotion, lineage, and outbox publication. Within the runner, `execute_dbt_run` currently creates concrete storage, DuckDB, subprocess, environment, and temporary-filesystem dependencies while coordinating the complete run. Existing helper modules already contain useful pure functions and should remain lightweight.

The refactor must preserve the cross-language activity payload, artifact keys, fail-closed validation, one activity slot per process, resource limits, cancellation propagation, redaction, and the rule that Python never mutates PostgreSQL control-plane state.

## Goals / Non-Goals

**Goals:**

- Give execution orchestration one cohesive, injectable owner.
- Define structural interfaces with `typing.Protocol` so unit tests can supply small fakes without boto3, DuckDB, dbt, Temporal, or environment patching.
- Separate application sequencing from concrete storage, database, subprocess, and temporary-directory mechanics.
- Preserve pure functions where state or substitution provides no benefit.

**Non-Goals:**

- Change the dbt command, model selection, generated project files, resource limits, S3 prefixes, or materialization result fields.
- Introduce a dependency-injection framework, abstract factory hierarchy, repository pattern, or class wrapper for every helper function.
- Move Rust-owned materialization or Lake-promotion behavior into Python.
- Make multi-object S3 publication atomic or add artifact cleanup/compensation; a failed run's unreferenced prefix remains harmless under the existing retention model.

## Decisions

### Use a focused executor with Protocol-defined collaborators

Create a `DbtRunExecutor` application service whose async `execute(request)` method owns the existing ordered use case:

1. Open a private run worktree.
2. Hydrate and sanitize the requested project revision.
3. Stage a snapshot of workspace Lake inputs into the target DuckDB database.
4. Render platform-owned source, test, profile, and project files using existing pure functions.
5. Invoke the limited dbt process.
6. reject timeout, non-zero exit, missing artifacts, malformed artifacts, or an invalid requested-model result.
7. Write redacted logs, then publish the validated database and artifacts.
8. Return the unchanged result payload only after publication succeeds.

Define small structural ports in `apps/dbt-runner/runner_ports.py`:

- `RevisionHydrator.hydrate(request, worktree)` owns retrieval of revision objects and delegates layout/package enforcement.
- `LakeInputStager.stage(workspace_id, target_database, worktree)` returns staged table names.
- `DbtProcessRunner.run(command)` asynchronously returns an immutable `ProcessResult` containing byte output, exit code, and timeout state; its concrete implementation owns configured timeout and memory limits.
- `ArtifactPublisher.publish(artifact_set, workspace_id, run_id)` uploads a fully validated artifact set and returns immutable artifact locations.
- `WorktreeFactory.create()` returns a context manager yielding a private `Path` and guaranteeing cleanup.

Protocols will not use `@runtime_checkable`; static structural typing and behavior-focused tests are sufficient. Dependencies are provided through the executor constructor and retained as private fields.

Alternatives considered:

- Keep free functions and patch module globals in tests. This leaves orchestration coupled to environment and infrastructure globals and makes ordering assertions brittle.
- Create abstract base classes. They add inheritance coupling and runtime machinery without benefit over Python's structural typing.
- Introduce a class for every validator and renderer. Those operations are deterministic transformations and remain clearer as functions.

### Place orchestration and adapters in cohesive modules

Use the following target organization, adapting names only if implementation reveals an existing module is the more cohesive home:

```text
apps/dbt-runner/
  app.py                 immutable wire request/result compatibility exports
  runner_execution.py    DbtRunExecutor and execution-owned artifact values
  runner_ports.py        Protocols and ProcessResult
  object_storage.py      configured S3 client, revision hydrator, publisher
  lake_catalog.py        existing path/snapshot functions plus DuckDB stager
  runner_limits.py       existing limit functions plus limited process adapter
  run_worktree.py        temporary-worktree adapter
  runner_validation.py   unchanged pure validation/rendering functions
  project_layout.py      unchanged pure layout enforcement
  platform_packages.py   unchanged platform package hydration
  temporal_worker.py     composition root and Temporal activity adapter
  tests/
    test_app.py           existing focused functional tests
    test_runner_execution.py  fake-based orchestration tests
```

`app.py` remains a compatibility-facing import location for `RunRequest`, `RunnerExecutionError`, and `execute_dbt_run` if needed by the worker or tests, but delegates execution to the composed executor. The implementation should avoid cyclic imports by keeping Protocols dependent only on standard-library types and small execution value objects.

Alternative considered: place all concrete adapters in one `runner_adapters.py`. Storage, DuckDB, subprocess, and worktree lifecycles change for different reasons, so their existing or focused modules provide clearer boundaries without excessive fragmentation.

### Keep Temporal lifecycle concerns at the transport boundary

`temporal_worker.execute_dbt` continues to decode `RunRequest`, start and stop its heartbeat task, propagate `asyncio.CancelledError`, update bounded Prometheus labels, log run identity, and translate `RunnerExecutionError` into the same non-retryable `ApplicationError`. It obtains the production executor from a small composition function and invokes it.

The executor itself does not import Temporal or Prometheus. Cancellation still arrives through cancellation of the awaited process adapter; that adapter must kill and await its child before re-raising. The worktree context manager then cleans local files during stack unwinding.

Alternative considered: create a stateful `DbtActivity` class containing heartbeat and metrics behavior. Temporal already defines the activity boundary, and retaining a thin function avoids mixing transport lifecycle with the execution use case.

### Preserve validation-before-publication and existing failure ownership

The executor builds an immutable artifact set only after manifest and run-results validation succeeds. The publisher accepts that validated set, preventing orchestration from uploading the target database or metadata before validation. Publication can still fail after one or more objects upload; no result is returned, Rust performs no Lake promotion, and existing retention can remove the unreferenced run prefix.

Known safe `RunnerExecutionError` messages remain bounded and redacted. Unexpected adapter exceptions continue to escape as unexpected failures so existing Temporal failure semantics are unchanged. No new retry, transaction, idempotency, or compensation boundary is introduced.

### Test collaboration behavior with explicit fakes

Use small state-recording fakes implementing the Protocols rather than broad mocks. Tests will cover the successful order and output plus material failure paths:

- hydration failure prevents staging, process execution, validation publication, and result return;
- staging failure prevents process execution and publication;
- timeout and non-zero dbt exit produce the existing safe errors and prevent publication;
- missing, malformed, failed, or mismatched artifacts prevent publication;
- successful validation publishes exactly the database, manifest, run results, and redacted log and returns unchanged keys;
- cancellation propagates, kills/awaits the child in the concrete process adapter, and closes the worktree;
- worktree cleanup occurs on success and every failure path;
- the Temporal adapter preserves heartbeat shutdown, outcome metrics, cancellation, and error translation.

Existing dbt/DuckDB integration coverage remains the closest suitable verification for generated source graphs. Compose failure-path tests remain environment-dependent and should be run when their services are available, with unavailable prerequisites reported rather than treated as unit-test failures.

## Risks / Trade-offs

- [Too many interfaces could obscure a linear pipeline.] -> Limit Protocols to external side-effect boundaries and keep rendering/validation functional.
- [Moving symbols could break runner imports or the Docker entrypoint.] -> Preserve compatibility exports in `app.py` and verify container imports plus the existing worker command.
- [A fake can satisfy a Protocol while behaving unlike boto3, DuckDB, or a subprocess.] -> Retain focused adapter tests and the existing dbt/DuckDB and Compose integration suites.
- [Cancellation behavior could change during indirection.] -> Keep `CancelledError` unwrapped, test process termination and worktree cleanup explicitly, and retain Temporal failure-path verification.
- [Sequential S3 uploads can leave partial artifacts.] -> Preserve current behavior and never return a result before all uploads finish; atomic publication is out of scope.

## Migration Plan

Implement behind the unchanged Temporal activity entrypoint, first introducing value objects and Protocols, then concrete adapters, then the executor, and finally switching worker composition. Run the Python unit suite and static checks after each boundary is introduced, followed by contract/import and environment-dependent dbt failure-path verification.

Deploy as a replacement dbt-runner image without coordinated API, worker, database, or browser deployment. Roll back by restoring the previous runner image; request/result payloads and persisted/storage layouts are unchanged.
