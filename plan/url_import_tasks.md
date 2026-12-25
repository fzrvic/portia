# URL import implementation tasks

The [URL import plan](url_import_plan.md) defines the behavior and proposed contract. Each task below can be tracked and reviewed independently.

| Task | Area | Depends on |
| --- | --- | --- |
| URL-1 | Backend API and persistence | Proposed contract |
| URL-2 | Worker HTTP downloader | Proposed contract and download policy |
| URL-3 | Worker import runner and Temporal | URL-1 repository interface and URL-2 downloader interface |
| URL-4 | Frontend | Proposed contract for development, URL-1 and URL-3 for live verification |
| URL-5 | MCP tools | URL-1 application service |
| URL-6 | End-to-end verification and rollout | URL-1 through URL-5 |

## URL-1 · Backend API and persistence

- [ ] Add the URL job model, status and error mapping, workspace-scoped repository contract, SQLx adapter, and an additive migration. Store the execution URL separately from response fields. Test workspace deletion and raw asset removal against the new foreign keys.
- [ ] Implement submission and lookup in the URL import service. Validate URL syntax, supported schemes and ports, names and filename extension when provided, before writing a job. Keep name and path rules aligned with other imports.
- [ ] Persist the job and its outbox entry together. Agree the envelope and task kind with URL-3. Never report acceptance when either durable write failed. Include settings for limits and feature availability.
- [ ] Wire the service into `AppState`, register submission, status, and availability routes, and document the contract in `docs/openapi.yaml`.
- [ ] Test clean and upgrade migrations, valid and invalid submissions, bounded input, workspace isolation, transaction rollback, and status serialization without the input URL.

**Acceptance** — The API returns a pollable `202`, the job survives an API restart, and lookups are workspace-scoped. Submission validates input without calling the source host.

## URL-2 · Worker HTTP downloader

- [ ] Implement a downloader in `raw_assets/url/client.rs` and keep destination policy in a focused module. Define a narrow interface for streaming a URL into a staged file and reporting sanitized response metadata and progress.
- [ ] Enforce public destinations on the request and each redirect, verify TLS using the deployment trust store, and enforce the egress policy at the connection boundary. Decide and document how proxy-based deployments meet the same policy before enabling the feature there.
- [ ] Implement GET streaming with timeouts, redirect limits, and max bytes. Use `Content-Length` as optional progress metadata and validate the actual byte count. Normalize response filenames using the raw asset filename validator.
- [ ] Test with an injected resolver and transport. Cover permitted destinations and policy denials, redirects, deadlines, unknown or incorrect lengths, byte limit enforcement, response filename validation, and diagnostic redaction. Keep tests independent of public services.

**Acceptance** — Supported file bytes reach a staged path, while rejected destinations, timeouts, or oversized responses return a typed error and leave no partial file exposed.

## URL-3 · Worker import runner and Temporal

- [ ] Register the URL task kind and workflow identity in `temporal/task_identity.rs` and dispatch in `temporal/client.rs`. Audit task identity, projection, and reconciliation for every place that enumerates job kinds. Implement the additions needed to keep status synchronized and recover stranded jobs.
- [ ] Add the workflow under `apps/api/src/workflows/`, its activity under `workflows/activities/`, and worker registration in `bin/worker.rs`. Use existing external-import workload governance and heartbeat conventions. Keep raw URLs in job storage and pass only IDs to Temporal.
- [ ] Implement the runner in `raw_assets/url/runner.rs`. Load the workspace-scoped job, claim the attempt, download and validate the staged content, then invoke existing raw asset file discovery and storage. Apply archive limits and preserve the original file alongside discovered files as supported by the repository.
- [ ] Persist progress and terminal state. Make retries safe across download completion, storage writes, raw asset creation, and job completion. Apply cleanup on failure or internal cancellation. Preserve only safe provenance in the published asset.
- [ ] Test the runner with mocked downloader, repositories, and storage. Cover successful imports, deterministic replay after partial completion, retryable and permanent failures, invalid file types, cleanup, and job completion only after persistence.

**Acceptance** — The worker can restart during a job, recover the import as allowed by its retry policy, and publish a single raw asset with usable file entries. SQL and the existing import workflows run alongside the new worker activity.

## URL-4 · Frontend

- [ ] Add typed URL import calls and job status definitions in `apps/web/src/services/api.ts`. Reuse existing request and job polling helpers where their status and cancellation semantics fit.
- [ ] Add `UrlImportPanel.tsx` and wire it into `DataRepositoryPage.tsx` and `components/repository/RawIngestionSection.tsx`. Follow the existing import tabs. Include an accessible URL field and the optional metadata fields. Explain that the link should point directly to a supported file.
- [ ] Handle submit, queued, streaming, completed, and failed states. Prevent duplicate clicks, cancel polling when the component unmounts or the workspace changes, and retain only the workspace and job IDs for resuming status within the session. Scope responses to the active workspace so stale requests cannot select another workspace’s asset.
- [ ] On completion, refresh the list and select the returned asset ID. On failure, explain the next corrective action using the backend error code. Handle unavailable capability consistently with server configuration. Keep URLs out of browser history, persistent client state, and telemetry.
- [ ] Test against mocked job responses while backend work proceeds. Verify form validation, duplicate clicks, progress with and without a total, terminal errors, workspace switching, refresh and selection, and the existing upload, Kaggle, and Google Drive tabs.

**Acceptance** — A user can paste a direct link, follow its import, and inspect the new raw asset without leaving the repository page.

## URL-5 · MCP tools

- [ ] Register `import_url` and `get_url_import_status` in `mcp/tools/mod.rs` and wire their implementations through `mcp/tools/raw.rs`. Use the URL service, workspace access checks, and the availability gate from URL-1.
- [ ] Define inputs, result fields, and errors in the MCP tool schemas. Keep the submitted URL out of returned data and ensure tool request logging redacts it. Document tool discovery and status polling.
- [ ] Test tool registration, workspace isolation, consistent submission and status behavior, and unchanged discovery for existing tools.

**Acceptance** — MCP and HTTP can submit and look up the same job with equivalent workspace scope, validation, and redaction.

## URL-6 · End-to-end verification and rollout

- [ ] Add Python API integration checks in `apps/api/tests/` using the existing integration helper. Use an injected or explicitly approved fixture origin in a controlled test setup. Exercise a CSV and a ZIP import through API, Postgres, Temporal, worker, and object storage. Verify stored files, Raw-to-Lake handoff, and a SQL query over the resulting data.
- [ ] Verify failed imports for unsupported content, network policy, byte limits, and processing errors. Check that temporary files and partial objects are cleaned up, that unapproved destinations receive no request, and that API or worker restarts do not duplicate an asset.
- [ ] Verify the UI against the live stack, run the relevant Rust tests and Python API and MCP suites, and build the frontend. Recheck SQL and existing import route contracts. External provider smoke tests can use fixtures where live credentials are unavailable.
- [ ] Apply migrations and deploy worker support before enabling API, MCP, and UI submission. Document the size, timeout, archive, and egress settings. Define rollback as disabling new submissions while workers drain already accepted jobs.

**Acceptance** — A user can import a fixture through the UI and query the resulting data. Operational checks cover failure recovery and safe rollout.
