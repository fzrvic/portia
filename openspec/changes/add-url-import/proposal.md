## Why

Portia users can upload a local file or import from Kaggle and Google Drive. A public file link currently requires a manual download and re-upload. URL import lets a user submit that link, follow the job, and inspect the resulting Raw asset in the same workspace.

## What Changes

- Add **Import from URL** alongside the existing sources in the Data Repository. The user supplies a direct file link and may add a display name, description, or filename override. After the job completes, the web app refreshes the Raw list and opens the imported asset.
- Support direct public HTTP and HTTPS links to CSV, JSON Lines, Parquet, SQLite, or bounded ZIP archives containing supported files. Each submission imports a snapshot. Users can submit the same link again to capture a later version.
- Add workspace-scoped HTTP submission, availability, and status endpoints and document them in OpenAPI. Add MCP tools that share the HTTP application service and access rules.
- Use a durable Temporal job for downloading, validation, and publication. Expose progress and a clear failure reason. Publish the asset only once its files are ready to use.
- Require public destinations and bounded worker downloads. Treat submitted URLs as sensitive and omit them from job responses, logs, asset metadata, and Temporal history.

Private or authenticated downloads, signed-link support, recurring refresh, desktop-local imports, and user-facing cancellation are outside this release.

## Capabilities

### New Capabilities

### Modified Capabilities

- `raw-data-ingestion`: Import public files into existing Raw inspection and Raw-to-Lake flows.
- `durable-workflows`: Add durable URL import dispatch, progress, and retry recovery.
- `protocol-interfaces`: Expose the use case through HTTP, OpenAPI, and MCP with equivalent workspace scoping and job outcomes.

## Impact

- **Backend and storage.** Raw Assets owns job state, download policy, and asset publication. Add an additive PostgreSQL migration and reuse the current raw asset and file layout in object storage. Existing assets need no data migration.
- **Worker.** Add URL import workflow and activity identifiers on the existing queue. Preserve the identifiers and contracts of current workflows. The worker makes outbound HTTP requests on behalf of the user and enforces the deployment's destination policy.
- **HTTP, MCP, and web.** Add endpoints, tool schemas, and a web import panel. Existing provider paths, MCP resources and templates, and transport behavior remain compatible.
- **Rollout.** Apply the migration and deploy worker support before enabling submission. To roll back, disable new submissions while accepted jobs drain and keep status accessible. Preserve the additive schema and completed Raw assets.
