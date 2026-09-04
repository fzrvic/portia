## 1. Execution contracts and ports

- [x] 1.1 Introduce immutable process/artifact execution values and `typing.Protocol` contracts for revision hydration, Lake staging, dbt process execution, artifact publication, and worktree creation in `apps/dbt-runner/runner_ports.py`; verify the module imports with `python3 -m py_compile apps/dbt-runner/runner_ports.py`.
- [x] 1.2 Preserve `RunRequest`, `RunnerExecutionError`, and runner result payload compatibility while arranging imports to avoid cycles; verify existing request-validation tests pass with `python3 -m unittest discover -s apps/dbt-runner/tests -p 'test_*.py'`.

## 2. Concrete infrastructure adapters

- [x] 2.1 Extract configured S3 construction, revision hydration, and validated artifact publication into cohesive concrete adapter types in `apps/dbt-runner/object_storage.py`; add focused fake-client tests for safe-key rejection, missing revisions, exact artifact keys, and upload failure propagation, then run the dbt-runner unit suite.
- [x] 2.2 Add a DuckDB Lake input-stager adapter alongside the existing pure Lake catalog path/snapshot functions; verify missing-catalog failure, private snapshot use, table staging, connection closure, and unchanged table-name results in focused tests.
- [x] 2.3 Add a limited dbt process-runner adapter around the existing resource-limit functions and a temporary-worktree factory that guarantees cleanup; verify timeout, cancellation child termination/awaiting, configured limits, and cleanup on success and failure in unit tests.

## 3. Object-oriented execution use case

- [x] 3.1 Implement `DbtRunExecutor` in `apps/dbt-runner/runner_execution.py`, inject the Protocol collaborators, and preserve the current ordered hydration, staging, rendering, dbt build, validation, redacted-log, publication, and result flow; verify the success path using state-recording fakes.
- [x] 3.2 Add `apps/dbt-runner/tests/test_runner_execution.py` coverage proving each hydration, staging, timeout, non-zero exit, missing/malformed/failed/mismatched artifact, publication, and cancellation failure stops downstream work and always closes the worktree; run `python3 -m unittest discover -s apps/dbt-runner/tests -p 'test_*.py'`.

## 4. Temporal adapter and composition

- [x] 4.1 Compose the production adapters and executor at the dbt-runner boundary, delegate the existing `execute_dbt_run` entrypoint to it, and update `apps/dbt-runner/Dockerfile` to copy new modules; verify `python3 -c 'import sys; sys.path.insert(0, "apps/dbt-runner"); import app, temporal_worker'` succeeds.
- [x] 4.2 Keep `temporal_worker.execute_dbt` focused on request decoding, heartbeat lifecycle, bounded metrics, logging, cancellation, and error translation; add tests for completed, failed, unexpected, and cancelled outcomes plus heartbeat shutdown, then run the full dbt-runner unit suite.

## 5. Compatibility and regression verification

- [x] 5.1 Run `python3 apps/api/tests/verify_dbt_api_contract.py`, `python3 apps/api/tests/verify_temporal_workflows.py`, and `cargo test --manifest-path apps/api/Cargo.toml --lib` to confirm the Rust/Python activity payload, Temporal identifiers, HTTP/OpenAPI behavior, and MCP parity remain unaffected.
- [x] 5.2 Build the `dbt-runner` container and run `python3 apps/api/tests/verify_dbt_lake_failure_paths.py` when its Compose prerequisites are available, confirming dbt failure, timeout, cancellation, lost-worker recovery, and failed Lake promotion preserve the prior canonical table; report skipped environmental prerequisites explicitly.
