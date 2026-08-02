# LearnSQL

An interactive SQL workbench for exploring sample databases. The React client provides a Monaco-based editor, schema browser, results view, dataset picker, and query history. Query execution is owned by the backend: the browser submits SQL to the selected remote environment and receives its results and telemetry.

## What is in this repository

| Area | Technology | Responsibility |
| --- | --- | --- |
| `apps/web` | React 19, TypeScript, Vite, Monaco | The browser UI and API/WebSocket client. |
| `apps/api` | Rust, Axum, SQLx, SQLite, DuckDB | Remote-environment API, backend SQL execution, database migrations, and telemetry WebSocket. |
| `apps/api/migrations` | PostgreSQL SQL | Schema for users, workspaces, engines, storage, environments, datasets, and query executions. |
| `docker-compose.yml` | Docker Compose, PostgreSQL 16 | Local PostgreSQL plus production-style API and static-web containers. |

The API seeds a development user, a default workspace, and DuckDB/SQLite data environments on its first connection to an empty PostgreSQL database.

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
npm run db:up
npm run dev:api
npm run dev:web
```

Open <http://localhost:5173>. The API listens at <http://localhost:4000> and exposes workspace telemetry at `ws://localhost:4000/ws/workspaces/:workspace_id`.

The default local PostgreSQL connection is:

```text
postgres://learnsql:learnsql_password@localhost:5432/learnsql_db
```

Set `DATABASE_URL` before starting the API to use a different PostgreSQL instance. The API runs migrations automatically.

### Containerized stack

To build and start PostgreSQL, the API, and the web server together:

```bash
docker-compose up --build
```

The web container is served at <http://localhost:5173>, and the API at <http://localhost:4000>. Stop the stack with `npm run db:down` (this removes the Compose resources but retains the named PostgreSQL volume).

> **Sample-data note:** SQLite template files are intentionally ignored by Git and are not copied into the API image. Generate them as above for local development. A container build that needs backend sample datasets must supply `apps/api/data/templates/*.db` as a build/runtime asset.

## Query architecture

1. Select or create a workspace, then select a remote DuckDB or SQLite environment.
2. Load a sample dataset—Chinook, Northwind, or E-commerce—into that environment's backend data repository.
3. Run SQL with the editor (use <kbd>Ctrl</kbd>+<kbd>Enter</kbd>). The frontend sends it to the API; the selected backend environment executes it and returns the result.
4. The browser sends query status updates over WebSocket. The API persists execution history in PostgreSQL and broadcasts updates to clients subscribed to that workspace.

The backend is the execution authority. Environment databases live under `apps/api/data/env_storage/` in local development; in a deployment, this storage belongs to the API runtime. The ongoing architecture migration removes browser-side DuckDB-WASM execution and local client-side database loading. Do not add new features that rely on either path.

## API documentation

The README documents system behavior and how to run it, not a hand-maintained endpoint reference. As the backend contract settles, publish an OpenAPI specification and serve Swagger UI from the API; that provides an executable, versioned API reference without duplicating routes here.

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
- The frontend currently targets `localhost:4000` directly. Deployments on another host need a matching API URL and WebSocket endpoint configuration.
- DuckDB-WASM-related frontend code is transitional compatibility code, not part of the target execution architecture.
