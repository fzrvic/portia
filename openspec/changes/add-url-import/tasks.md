## 1. Backend API and persistence

- [x] 1.1 Add an additive migration, URL job model, feature-owned repository, and atomic job/outbox submission. Verify clean and upgrade migrations, rollback on failed dispatch persistence, and workspace isolation.
- [x] 1.2 Wire submission, status, and availability into Axum and OpenAPI. Write Python contract checks in `apps/api/tests/verify_url_import_api.py` for accepted and rejected input, status, and URL redaction.

## 2. Worker HTTP downloader

- [x] 2.1 Build the streaming downloader and enforce destination checks, TLS, redirect, deadline, file, and byte limits. Unit-test with injected resolver and transport.
- [x] 2.2 Verify safe filename handling, progress with unknown size, and no published data after policy rejection or response failure.

## 3. Worker runner and Temporal

- [x] 3.1 Add the URL workflow, activity, stable identity, outbox dispatch, and worker registration. Verify restart between acceptance and dispatch.
- [x] 3.2 Reuse raw discovery and storage, record progress, and implement cleanup and retry recovery. Test retry after asset publication, internal cancellation, and partial storage failure.

## 4. Frontend

- [x] 4.1 Add typed URL job calls and the Import from URL panel. Use mocked API responses to test validation, duplicate clicks, and progress.
- [x] 4.2 Resume polling within the session by workspace and job ID. Test stale response handling, failure feedback, and opening the completed asset. Run the web build and lint.

## 5. MCP

- [x] 5.1 Register `import_url` and `get_url_import_status`, delegating to the same service and availability setting. Verify tool discovery, workspace isolation, and HTTP/MCP parity with Python contract checks.

## 6. Integration and rollout

- [x] 6.1 Verify CSV and ZIP imports with a controlled fixture, including API, Temporal, worker, storage, Raw-to-Lake, and SQL. Verify restart, failure recovery, and existing provider regressions.
- [x] 6.2 Run Rust tests and the architecture verifier. Document migration and worker-first enablement, destination policy settings, and rollback. Validate the OpenSpec change strictly before archiving.

## Verification status

- Passed strict OpenSpec validation, the 225-test Rust suite, four opt-in PostgreSQL and object-storage checks, and the 12-check architecture verifier.
- Passed web build, lint with existing warnings, the workspace client tests, and the Playwright import submission, resume, and completion check against mocked responses.
- Passed the live API and MCP checks and preserved an accepted job across an API restart while the worker was stopped. The restarted worker picked it up and rejected the restricted destination.
- Verified CSV and ZIP publication, retry idempotency, and cancelled candidate cleanup using an injected file transport with real PostgreSQL and RustFS. The live USGS CSV drill passed through trusted proxy URL import, Temporal, object storage, Raw-to-Lake, dataset reconciliation, SQL, and the Workbench UI. ZIP verification used the injected fixture. Set `URL_IMPORT_CSV_FIXTURE` and `URL_IMPORT_ZIP_FIXTURE` to approved public fixtures on a deployment with direct worker egress, then run `python3 apps/api/tests/verify_url_import_api.py`.

- Added opt-in HTTPS proxy support with a worker-level exact hostname allowlist and optional CA bundle. A local proxy fixture verified CONNECT routing and rejection of unapproved hosts. The configured downloader streamed the official USGS CSV in an isolated test with TLS verification. The shared Cloud worker remains in direct mode.
