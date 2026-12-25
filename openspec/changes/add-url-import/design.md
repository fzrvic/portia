## Context

Portia already has import panels, workspace-scoped job records, raw file discovery, S3-compatible object storage, and a Temporal dispatch outbox. URL import adds an outbound download source to that pipeline. The original [implementation plan](../../../plan/url_import_plan.md) provides the feature scope. This design specifies the publication and recovery behavior for implementation.

## Goals / Non-Goals

**Goals**

- Create an immutable Raw asset suitable for existing inspection, Lake ingestion, and dataset workflows.
- Make job acceptance durable and keep progress and outcome available through both HTTP and MCP.
- Let a worker retry or stop an import without duplicating an asset or exposing partially stored files.

**Non-Goals**

- Private destinations, authenticated downloads, signed-link support, local desktop imports, recurring refresh, and user-facing cancellation.

## Decisions

### 1. Application boundaries

| Area | Responsibility |
| --- | --- |
| `raw_assets/url/` | Validate inputs, submit jobs, enforce download policy, and coordinate worker execution and cleanup. |
| `raw_assets/repository/` | Own job and attempt records, guarded state transitions, and transactional publication. Keep SQLx inside concrete adapters. |
| `routes/raw_assets.rs` and `mcp/tools/raw.rs` | Apply existing workspace access rules and map wire inputs and errors to the same application service. |
| `workflows/` and `temporal/` | Dispatch by job identity, schedule the activity, provide heartbeat and cancellation signals, and reconcile dispatch or workflow failure. |
| `apps/web/src/` | Submit and poll jobs, render status, and open the resulting Raw asset. |

Use narrow collaborator interfaces for the downloader, storage, and job persistence. Keep HTTP fetching out of the API request path and business orchestration out of Temporal activities.

### 2. HTTP and MCP contract

All HTTP paths below are relative to `/api/workspaces/{workspaceId}/raw/url`.

| Operation | Contract |
| --- | --- |
| `GET /capability` | Return `{ "enabled": false }` or `{ "enabled": true }` for new submissions. Apply the usual workspace access rules. |
| `POST /import-jobs` | Accept `url` and optional `name`, `description`, and `file_name`. Return `202 Accepted`, a job snapshot, and a `Location` header pointing to status after the transaction commits. Use `400` for invalid inputs and `503` for disabled submission. |
| `GET /import-jobs/{jobId}` | Return the same job shape. Return `404` for a missing job or a job outside the authorized workspace. Status remains available when new submissions are disabled. |
| MCP `import_url` and `get_url_import_status` | Use the same request fields, submission gate, workspace lookup, and job DTO. Keep MCP authentication, error mapping, transport, and existing Raw resources and templates. Register both tools in discovery and document their schemas. |

The job snapshot contains `id`, `workspace_id`, `status`, `display_name`, `source_host`, `bytes_downloaded`, `max_bytes`, and the usual job timestamps. Include `total_bytes` only when the response supplies a usable total. Include the resolved `file_name` when available and `raw_asset_id` on success while the asset still exists. Failed jobs carry a safe `error_code` and `error_message`. The submitted URL belongs only in the request and internal worker job data.

The API validates syntax, input length, scheme, port, and optional filename and metadata before writing the job. If the user omits the display name, show the source host while queued and use the resolved filename stem for the completed asset. A new accepted submission creates a new job. The UI suppresses repeated clicks and avoids automatically retrying an ambiguous submit response. The durability guarantee applies to retries of an accepted job.

### 3. Acceptance, dispatch, and terminal states

Add a URL import job table with workspace and job identity, an optional foreign key to the published asset, progress, safe result fields, and a nullable execution URL. Keep attempt ownership and cleanup information durable. Use an additive migration and follow existing deletion rules for workspaces and Raw assets. When a published asset is later deleted, its job remains completed and may have no asset link.

The PostgreSQL adapter writes the job and outbox envelope in one transaction. Reuse the existing outbox insert through a connection-scoped adapter method that participates in the job transaction. Dispatch with a URL import task kind, stable `url-import-<job-id>` workflow identity, and a payload containing only the workspace and job IDs. Treat an already-started workflow as an acknowledged dispatch.

| State | Meaning |
| --- | --- |
| `QUEUED` | Durable job and dispatch intent exist. |
| `RUNNING` | The worker has claimed the job. It stays running through retryable activity failures and may reset byte progress when a new attempt starts. |
| `COMPLETED` | Object writes finished and asset, file, and job records were committed. A late retry returns the stored result. |
| `FAILED` | Input or policy failed permanently, retry attempts were exhausted, or dispatch failed permanently. |
| `CANCELLED` | Internal cancellation took effect before publication. The first release has no cancel button or URL-specific cancellation endpoint. |

Use the job row as the status source. Wire outbox exhaustion and workflow terminal outcomes into guarded reconciliation so a job cannot remain queued or running indefinitely after a known terminal failure. An absent workflow before dispatch is normal. Never reconcile to completed solely from Temporal status. Completion requires the committed asset and job transaction. Clear the execution URL as part of the terminal update.

### 4. Download and validation

- Use a dedicated streaming GET client with HTTPS hostname and certificate verification. Send no user cookies, Authorization headers, or forwarded application headers. Allow only public HTTP and HTTPS destinations on their default ports and reject userinfo and HTTPS-to-HTTP redirects.
- Validate the destination for the initial request and every redirect. Enforce public-address policy at the actual connection boundary for IPv4 and IPv6. If a proxy owns destination resolution, enable URL import only when that proxy enforces the equivalent policy. Keep production policy in place when running controlled integration fixtures by injecting a test transport or using an approved public fixture.
- Direct mode remains the default. An explicitly configured trusted proxy may handle HTTPS on port 443 for exact DNS hostnames on a worker-level allowlist. Apply the list to the initial request and each redirect. Use only the configured proxy and allow a deployment-supplied PEM CA bundle while retaining TLS verification. Reject invalid settings at worker startup.
- Bound redirects, connection time, idle reads, total activity duration, streamed bytes, and archive expansion. Start with a 1 GiB download cap, matching other Raw imports, and document operator settings and archive limits. Use declared length as an early check and optional progress hint. Enforce the limit on actual bytes even without a declared length.
- Resolve the filename from the explicit override, a safe response filename, then a safe URL path filename. Reuse Raw filename and format rules. Verify supported content, including rejecting HTML served with a success status. Apply bounds on expanded bytes and entry count before exposing ZIP contents.
- Classify validation, policy, format, and size failures as permanent. Use bounded retries for transient network or storage failures. Heartbeat during longer operations and throttle progress writes. Use safe error codes such as `DESTINATION_BLOCKED`, `DOWNLOAD_TOO_LARGE`, and `UNSUPPORTED_FORMAT`. Exclude URLs, headers, response bodies, and filesystem paths from telemetry and errors.

### 5. Publication, concurrency, and cleanup

Use a guarded worker claim and a distinct candidate asset ID for each attempt. Every candidate uses the existing Raw storage layout under its own ID. This prevents a timed-out attempt from overwriting files written by a replacement. A job has at most one committed asset ID, and that published ID stays stable.

1. Record the attempt and candidate ID before creating files or uploading objects. Stage and validate content locally, then upload the candidate's objects. At this point the candidate has no visible Raw asset row.
2. In one PostgreSQL transaction, confirm the attempt still owns the job, insert the Raw asset and file rows, and mark the job completed with the winning asset ID. Use a connection-scoped repository insert for the asset and files so no intermediate database state is visible. If an attempt loses ownership or cancellation wins before the transaction, it cannot publish.
3. After publication, remove local staging. A post-commit cleanup error does not fail the job or delete the winning asset. If the outcome of the commit is uncertain, read the job before cleaning the candidate.
4. On failure or interruption, remove local staging and schedule cleanup for unpublished candidates. Persist enough cleanup information to reconcile after a process crash and workspace deletion. Cleanup checks that the candidate is neither active nor published and can be repeated safely. A retry after commit returns the existing result without fetching again.

Keep safe provenance such as the source host, sanitized filename, and import timestamp. Permit re-import of a URL as an independent snapshot. Avoid a global source uniqueness rule.

### 6. Frontend and rollout

Add the panel beside the existing import providers. Show downloaded bytes and determinate progress only when the total is useful. Persist only workspace and job IDs for session resume. Cancel polling on unmount or workspace switch, ignore stale responses, and refresh and select the asset on completion. When submission is disabled, the panel still allows an existing job to be inspected.

Default the server submission feature flag to off. Deploy the migration and update every consumer of the queue before switching it on. Rollback disables intake before draining workers. Keep status lookups, cleanup, the schema, and published assets available throughout the drain.

## Risks / Trade-offs

- **Cross-store atomicity.** Object storage and PostgreSQL need separate operations. Uploading an isolated candidate before committing metadata keeps incomplete assets out of Raw lists and requires durable cleanup.
- **Opaque public links.** Some origins omit usable names or a reliable length. The filename override and indeterminate progress cover those cases without a synchronous remote preflight.
- **Egress differences.** A deployment may restrict otherwise valid public sources. Return a destination or availability error and keep existing imports operating.
