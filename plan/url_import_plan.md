# Import data from a URL

Add **Import from URL** to the Raw Data section of the Data Repository, alongside file upload, Kaggle, and Google Drive. A user pastes a direct HTTP or HTTPS file URL, optionally supplies a name and description, and submits a background import. Portia shows progress and opens the resulting raw asset. The asset enters the existing Raw-to-Lake and dataset workflows.

The [implementation tasks](url_import_tasks.md) assign the API, worker, frontend, and release work separately.

## First release

- Support public direct file links in remote workspaces. Support CSV, JSONL/NDJSON, Parquet, SQLite, and ZIP archives containing supported files, using the existing raw importer. Document filename extensions and archive limits.
- Support HTTP on its default port and HTTPS on its default port. Prefer HTTPS in the UI and reject a redirect from HTTPS to HTTP. Allow public query parameters and protect the submitted URL as sensitive data. Private sources, sign-in pages, custom credentials or headers, and signed-link support are outside the first release.
- An import creates a snapshot. A user can import from the same link again when the data changes. Retries of an accepted job reuse its identity and produce at most one raw asset.
- Keep the local desktop workspace flow outside this release. Expose the same remote submission and status behavior through HTTP and MCP. URL imports require no provider credentials.

## User flow

1. Open **Data Repository → Raw Data → Import from URL**.
2. Paste a link and optionally enter a display name or description. An optional filename override lets users supply a supported extension for a link whose response and path have no usable filename.
3. Submit and see the job move through queued, importing, and completed or failed. Show downloaded bytes. If the origin supplies a usable total, show progress against it. Otherwise, show indeterminate progress and the byte count.
4. On success, refresh the raw assets list and open the new asset by ID. On failure, show an actionable message and let the user submit a corrected link. Jobs continue when the user navigates away. Resume polling when the panel is reopened in the same workspace.

## Proposed HTTP and MCP contract

| Operation | Contract |
| --- | --- |
| Check availability | `GET /api/workspaces/{workspaceId}/raw/url/capability` returns `enabled` so the web client can use the server's submission flag. |
| Start import | `POST /api/workspaces/{workspaceId}/raw/url/import-jobs` with required `url` and optional `name`, `description`, and `file_name`. Return `202 Accepted` with a workspace-scoped job and its status URL. |
| Check import | `GET /api/workspaces/{workspaceId}/raw/url/import-jobs/{jobId}`. Return the same job shape, with progress and terminal outcome. Return `404` for a missing job or a job outside that workspace. |
| Job fields | `id`, `workspace_id`, `status`, `display_name`, `source_host`, `bytes_downloaded`, `max_bytes`, optional `total_bytes`, `file_name`, `raw_asset_id`, `error_code`, `error_message`, and the usual job timestamps. Omit the submitted URL from responses. |
| Job states | `QUEUED`, `RUNNING`, `COMPLETED`, and `FAILED`. Record the asset ID before reporting completion. Support cleanup if execution is cancelled internally. An end-user cancel action can follow separately. |
| Errors | Reject invalid input with `400` and unavailable capability with `503`. Record download, destination policy, timeout, size, format, and storage failures on the job with a stable code and safe message. |
| MCP | Add `import_url` and `get_url_import_status` alongside the existing provider tools. Both delegate to the same workspace-scoped application service and respect the same availability setting and validation. Add the tool schemas, registration and capability entries, and protocol tests. The existing raw asset resources can serve the result. |

Use the current runtime path convention in `routes/raw_assets.rs`. Document these exact paths and the corresponding API base in OpenAPI. Examples should demonstrate safe fields and synthetic links.

## Architecture

1. **API and persistence.** Put the new application service and job model under `apps/api/src/raw_assets/url/`, the repository contract and SQLx implementation under `raw_assets/repository/`, and the HTTP adapter in `routes/raw_assets.rs`. Add an additive Postgres migration for URL import jobs, workspace-scoped lookup, and the link to the resulting raw asset. Persist the job and its workflow dispatch record in the same transaction. A successful response means the job can be dispatched after an API restart.
2. **Temporal dispatch.** Add a URL import task kind, a stable workflow ID based on the job UUID, and dispatch through the existing outbox. Keep the workflow and activity thin. Pass just the workspace and job IDs through Temporal. Use the established projection and reconciliation conventions wherever the job is surfaced. The worker loads job parameters from the repository.
3. **Download and import.** Implement a URL-specific downloader and runner in the feature module. The runner gets the existing external import workload limit, stages the file, reuses raw file discovery and object storage, and publishes an asset with source type `URL`. Use a stable asset ID and recover any existing result on retry. Use the explicit filename override, a validated `Content-Disposition` filename, then the last usable path segment, in that order. Reuse `safe_file_name` and `RawAssetFormat`. Validate the response as file content, including rejecting HTML error or sign-in pages when served with a success status. Document how ambiguous names are handled and give users a filename correction path.
4. **Progress and recovery.** Persist progress at bounded intervals and heartbeat the activity during long downloads. Use a staging location owned by the attempt. Publish files and the asset in the existing raw asset lifecycle and recover if final job completion fails. Remove staged files and compensate partial storage writes when a job fails. Classify errors so bounded retries cover transient network or storage failures and terminal input errors fail promptly.
5. **Data handling.** Store the submitted URL in worker-readable job data with the same access controls as other private job data. Keep it out of workflow payloads and history, status responses, tracing, and persistent asset metadata. Clear it on terminal completion once the worker no longer needs it. Keep the source host, safe filename, and import timestamp for provenance. Use opaque IDs for storage paths and structured, redacted diagnostics.

## Worker download policy

- Use a dedicated HTTP client and restrict outbound traffic to allowed public destinations. Validate the URL, scheme, userinfo, port, hostname, and resolved addresses before connecting. Reject private and special-purpose addresses, including loopback, link-local, and cloud metadata destinations, for IPv4 and IPv6.
- Check every redirect using the same policy and cap redirects. Ensure the actual connection uses an approved address and preserves hostname and TLS verification. If an egress proxy resolves names, require it to enforce the equivalent policy. The worker should fail the import safely when the deployment cannot enforce its egress rules.
- Send a bounded GET without user cookies, Authorization, or forwarded application headers. Set connect, idle-read, and total time limits. Check declared length early when present, then enforce limits against actual streamed bytes. Bound decompression and ZIP processing by expanded bytes, file count, and safe paths before exposing any extracted files.
- Apply existing workload limits and make the maximum download size configurable, with a proposed starting default of 1 GiB to match the other providers. Cap progress writes and keep telemetry labels low-cardinality. Report terminal causes without including URLs, headers, response bodies, or filesystem paths.
- Deploy behind a shared feature gate for HTTP, MCP, and the web UI until every worker that can consume the queue supports the workflow. Configure environment egress for approved destinations and document that otherwise valid public links may be unavailable under a restricted network policy.
