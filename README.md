# Portia — Mini Personal Data Warehouse

A mini personal data warehouse and interactive SQL workbench for exploring and transforming data. The React client provides a Monaco-based editor, schema browser, results view, dataset picker, and query history. Query execution is owned by the backend: the browser submits SQL to the selected remote environment and receives its results and telemetry.

## What is in this repository

| Area | Technology | Responsibility |
| --- | --- | --- |
| `apps/web` | React 19, TypeScript, Vite, Monaco | The browser UI, async query-job client, and SSE history subscriber. |
| `apps/api` | Rust, Axum, SQLx, SQLite, DuckDB | Remote-environment API, read-only query scheduler, database migrations, and SSE job events. |
| `apps/api/migrations` | PostgreSQL SQL | Schema for users, workspaces, engines, storage, environments, datasets, and query executions. |
| `docker-compose.yml` | Docker Compose, PostgreSQL 16, RustFS | Local PostgreSQL, RustFS S3 compatible storage, API and static-web containers. |


The API seeds a development user, a default workspace, and DuckDB data environments on its first connection to an empty PostgreSQL database.

## Prerequisites

- Node.js 20+ and npm
- Rust toolchain with Cargo
- Python 3 (to generate the sample SQLite files)
- Docker and Docker Compose (for PostgreSQL or the containerized stack)

## Run locally

Install the web dependencies once:

```bash
npm install
```

Generate the three backend sample databases. Run this from `apps/api` so the files are placed where the API expects them:

```bash
cd apps/api
python3 seed_all_datasets.py
cd ../..
```

Start PostgreSQL, then run the API and web app in separate terminals:

```bash
cp .env.example .env
npm run db:up
npm run dev:api
npm run dev:web
```

Open <http://localhost:5173>. Vite proxies browser API and SSE requests under `/api` to the API at <http://localhost:4000>.

The default local PostgreSQL connection is:

```text
postgres://portia:portia_password@localhost:5432/portia_db
```

Set `DATABASE_URL` before starting the API to use a different PostgreSQL instance. The API runs migrations automatically.

### Containerized stack

To build and start PostgreSQL, the API, and the web server together:

```bash
cp .env.example .env
docker compose up --build
```

Set non-default ports or development credentials in `.env` before starting. The web container is served at <http://localhost:5173> and proxies browser API/SSE traffic to the API; PostgreSQL and the API remain directly available at <http://localhost:5432> and <http://localhost:4000> for development. Stop the stack with `npm run db:down` (this removes the Compose resources but retains the named PostgreSQL volume).

> **Sample-data note:** SQLite template files are generated assets and are intentionally ignored by Git. Generate them as above for host development; the API image generates and packages them during its build.

## Query architecture

1. Select or create a workspace, then select a remote DuckDB environment.
2. Use the Data Repository page to place an immutable CSV, JSONL, Parquet, SQLite, or ZIP asset in **Raw**. Select discovered raw files to create DuckLake tables in **Lake**, then save selected lake tables as a reusable **Dataset**. Every committed dataset is reconciled into each environment database automatically.
3. Run SQL with the editor (use <kbd>Ctrl</kbd>+<kbd>Enter</kbd>). The API persists a read-only query job, starts its Temporal workflow, and retains at most 1,000 result rows.
4. The initiating browser polls the durable job and fetches its completed result. SSE broadcasts editor-job status changes to other clients viewing the workspace.

SQLite query environments are no longer supported. Existing SQLite environment records, files, and query history are retained for deferred cleanup, but those environments are excluded from active listings, schema access, query submission, provisioning, and refresh. Historical SQLite query results remain readable; rerunning them or saving them as new Lake tables is unsupported. SQLite files remain supported as Raw imports and bundled templates.

The backend is the execution authority. Raw assets and DuckLake Parquet data are stored in S3-compatible object storage (RustFS in Compose); local repository paths are transient worker caches. DuckLake catalogs and environment databases live under `apps/api/data/env_storage/` in host development and `/app/data/env_storage/` in the API container. Every environment owns one stable local `.duckdb` database, so dataset reconciliation and SQL execution continue to query local files. Temporal durably schedules Kaggle imports, Raw-to-Lake imports, dataset reconciliation, and query executions on the `portia-jobs` task queue. The API only validates requests and starts workflows; the worker performs the database and file operations. The browser only submits jobs and displays results. Do not add browser-side database execution or client-authored execution telemetry.

### DuckLake extensions

The API image downloads the version-matched DuckLake and SQLite DuckDB extensions while building, then copies them into the runtime image. The running API never downloads extensions, so the production container does not require extension-repository network access.

### Public URL imports

In Data Repository → Raw Data, choose **URL** to import a direct public HTTP or HTTPS link to a CSV, JSON Lines, Parquet, SQLite, or ZIP file. The status panel shows download progress and opens the resulting Raw asset. For links without a usable filename, supply a filename and supported extension. The same job can be started and inspected through the MCP tools `import_url` and `get_url_import_status`.

The feature defaults to disabled. Apply database migrations and update all workers on the job queue before setting `URL_IMPORT_ENABLED=true` on the API. The default worker mode requires direct DNS and network access to public origins. URL downloads use the worker’s destination policy, verified HTTPS, and default HTTP and HTTPS ports. Set `URL_IMPORT_MAX_BYTES` on the API to adjust the default 1 GiB limit for downloads and expanded ZIP content. ZIP imports support up to 1,000 archive entries.

For deployments that require a proxy, set `URL_IMPORT_TRUSTED_PROXY_URL` on every URL import worker to an operator-controlled HTTP or HTTPS proxy. Set `URL_IMPORT_PROXY_ALLOWED_HOSTS` to a comma-separated list of exact DNS names, such as `earthquake.usgs.gov`. Proxy mode accepts HTTPS on port 443 and checks the allowlist on each redirect. If the proxy requires a private certificate authority, set `URL_IMPORT_PROXY_CA_FILE` to a readable PEM bundle inside the worker. TLS certificate and hostname verification remain enabled.

The proxy must enforce public IP destinations when it connects, including blocking loopback, private, link-local, and metadata addresses. The worker's hostname list adds a separate restriction. Enable this mode only after verifying those proxy guarantees and confirming the proxy is reachable from the worker. The worker uses the explicitly configured proxy for these requests and fails invalid settings at startup.

For rollback, turn off `URL_IMPORT_ENABLED` first, then let the upgraded workers drain accepted jobs before replacing them. Status remains accessible while submission is disabled.

### Kaggle imports

Kaggle search and download run only in the API container. Set `KAGGLE_API_TOKEN` in an untracked `.env` file for local Compose or inject it with the production secret mechanism; never expose it to the browser or commit it. The current integration is intended for this single-user deployment. It searches the first 10 title matches and accepts direct `.sqlite`, `.sqlite3`, or `.db` files, plus `.zip` archives containing exactly one SQLite file. Kaggle downloads delivered as ZIPs are detected by their contents even when the selected source name is `.sqlite`. Each import requires an in-app license acknowledgement and becomes a raw repository asset; its SQLite tables are validated when the user explicitly imports that raw file into DuckLake.

`KAGGLE_IMPORT_MAX_BYTES` controls the remote download limit and defaults to 1 GiB. Imports are durable Temporal workflows with bounded retries and one concurrent Kaggle activity. An API restart does not interrupt an active import; the Temporal worker resumes it. Imported datasets retain Kaggle source, file, version, and license metadata. Deleting the source still preserves copies already loaded into environments.

### Temporal jobs

Compose starts the Temporal server, UI, API, and worker. The API and worker connect through `TEMPORAL_ADDRESS` (default `temporal:7233`) and use the `default` namespace unless `TEMPORAL_NAMESPACE` is set. Lake imports and database reconciliations return `202 Accepted` job resources; poll their `status` until `COMPLETED`, `FAILED`, or `CANCELLED`. Workflow IDs are deterministic (`kaggle-import-<job-id>`, `lake-import-<job-id>`, `dataset-reconciliation-<job-id>`, and `query-execution-<execution-id>`), so a request cannot silently create a second execution for the same persisted job.

### Private Rust query execution

Set the same `RUST_EXECUTION_TOKEN` in the Rust worker and Python orchestrator to enable private query execution. Compose passes it to both services and keeps the listener on its internal network. For host development, the worker defaults to `RUST_EXECUTION_ADDRESS=127.0.0.1:4001` and Python defaults to `RUST_EXECUTION_URL=http://127.0.0.1:4001`.

The Python activity `portia.query.execute_private` uses the accepted query ID as its operation handle. It submits the accepted versioned command, polls for Rust progress, and cancels by the same handle. Recent Python-routed outcomes stay recoverable for at least one day, including during query history pruning. Enabling the listener does not change workflow routing.

### Read-only query pilot

Use an isolated Compose project and a DuckDB environment in one test workspace. Build the API, Rust worker and Python orchestrator, apply migrations through API startup, and set the same `RUST_EXECUTION_TOKEN` for both workers. Set `MCP_API_TOKEN` and `MCP_LEGACY_SESSION_MODE=true` in this test stack so the verifier can negotiate MCP tasks across requests. The orchestrator uses `DATABASE_URL` and polls the same dedicated queue selected by `WORKFLOW_PYTHON_TASK_QUEUE`.

Start with `WORKFLOW_PYTHON_TASK_KINDS` and `WORKFLOW_PYTHON_WORKSPACE_IDS` empty for the Rust baseline. To enable the pilot for new queries, set `WORKFLOW_PYTHON_TASK_KINDS=query_execution` and set `WORKFLOW_PYTHON_WORKSPACE_IDS` to the single test workspace UUID, then recreate the API. Python starts the accepted workflow with its existing query ID. The Rust engine writes the existing result and progress records. Temporal permits two query activity attempts with a 10-second heartbeat timeout.

Run `python3 apps/api/tests/verify_query_pilot.py` with `QUERY_PILOT_WORKSPACE_ID`, `QUERY_PILOT_ENVIRONMENT_ID`, `MCP_API_TOKEN`, and `QUERY_PILOT_ORCHESTRATOR=rust` for the baseline or `python` for the pilot. Set `QUERY_PILOT_LATENCY_SAMPLES` to at least 20 to report p95 accepted-to-completed latency per interface. With the Python route enabled, set `COMPOSE_PROJECT_NAME` to the isolated project and opt into cancellation, worker-loss and rollback drills with `QUERY_PILOT_DISRUPTION_TESTS=1`. These drills restart test services.

To roll back, clear both routing variables and recreate the API. New queries go to Rust. Keep the Python orchestrator and the private Rust endpoint running until Python-owned outbox rows and active queries drain.

## API documentation

The README documents system behavior and how to run it, not a hand-maintained endpoint reference. The versioned [OpenAPI specification](docs/openapi.yaml) covers the Raw, Lake, Dataset, environment, and query APIs and can be opened by Swagger UI or another OpenAPI viewer.

## Model Context Protocol

The API includes a Streamable HTTP MCP server at `http://localhost:4000/mcp`. It is disabled unless `MCP_API_TOKEN` is set. MCP clients must send that value as an `Authorization: Bearer ...` header. The server exposes Portia workspaces, environments, schemas, repository records, and execution history as JSON resources, plus tools for read-only SQL execution and repository management. Query execution uses durable MCP tasks when the client advertises task support. Other clients wait synchronously for up to 55 seconds and receive an execution resource URI if the durable query is still running.

The MCP HTTP transport is stateless by default for compatibility with clients such as `mcp-remote`. Set `MCP_LEGACY_SESSION_MODE=true` only for legacy clients that preserve the `Mcp-Session-Id` response header and send it on every request after initialization.

Destructive MCP tools require `confirm: true` and the entity's exact current name.

For a generic MCP client or Inspector, use:

```text
Transport: Streamable HTTP
URL: http://localhost:4000/mcp
Header: Authorization: Bearer <MCP_API_TOKEN>
```

By default, MCP requests are accepted only for the loopback hosts `localhost`, `127.0.0.1`, and `::1`. Set `MCP_ALLOWED_HOSTS` to a comma-separated list of hostnames or `host:port` authorities for Docker-network, LAN, reverse-proxy, or public access; entries do not include a scheme or path. Browser-origin requests are rejected unless their exact origin is listed in the comma-separated `MCP_ALLOWED_ORIGINS` setting. Requests from ordinary server-side MCP clients do not carry an `Origin` header and need no origin entry.

## Useful commands

| Command | Purpose |
| --- | --- |
| `npm run dev:web` | Start the Vite development server. |
| `npm run build:web` | Type-check and build the web app. |
| `npm run dev:api` | Run the Axum API from `apps/api`. |
| `npm run build:api` | Build the API release binary. |
| `npm run db:up` | Start only PostgreSQL in the background. |
| `npm run db:down` | Stop the Compose stack. |

## Development notes

- Local generated databases (`*.db`) and build outputs are ignored. Re-run `seed_all_datasets.py` after deleting the API data directory.
- `npm run db:down` does not delete `postgres_data`. To reset the database completely, explicitly remove that named Docker volume after stopping the stack.
- The browser uses same-origin `/api`; the web container proxies it to the API, so the stack works from remote hosts without a browser-visible API hostname.
- Backend environment files must use persistent storage in production; container-local files are otherwise lost when the API container is replaced.
