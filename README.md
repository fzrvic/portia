# LearnSQL Monorepo 🚀

Enterprise interactive SQL learning workbench powered by **React**, **TypeScript**, **DuckDB WebAssembly**, **Axum (Rust)**, and **PostgreSQL**.

---

## 🏗 Monorepo Architecture

```text
learnSQL/
├── apps/
│   ├── web/                # React 19 + TypeScript + Vite + Monaco Editor Frontend
│   │   ├── src/
│   │   │   ├── components/  # SqlEditor, ResultsViewer, Sidebar, WorkspaceSelector, QueryHistoryDrawer
│   │   │   ├── services/    # duckdb.ts, sampleData.ts, api.ts, telemetryWs.ts
│   │   │   └── App.tsx
│   │   └── package.json
│   │
│   └── api/                # Axum + SQLx + Tokio Async Rust Backend
│       ├── migrations/     # 0001_initial_schema.sql (PostgreSQL DDL)
│       ├── src/
│       │   ├── models.rs   # User, Workspace, QueryEngine, Storage, Dataset, QueryExecution
│       │   ├── routes.rs   # REST API & WebSocket Real-time Telemetry Stream
│       │   └── main.rs
│       └── Cargo.toml
│
├── docker-compose.yml      # PostgreSQL 16 Database Service
├── package.json            # Monorepo Workspace scripts
└── README.md
```

---

## 🗄 Domain Entities & Relationships

- **User**: System user account (`id`, `email`, `name`). A user can own multiple workspaces.
- **Workspace**: Isolated workspace environment (`id`, `user_id`, `name`, `slug`).
- **QueryEngine**: Execution engine associated with a workspace (`DUCKDB_WASM`, `PRESTO`, etc.).
- **Storage**: Storage unit connected 1-to-1 with a QueryEngine (`LOCAL_VFS`, `S3`, etc.).
- **Dataset**: Registered dataset in a workspace (`SQLITE`, `CSV`).
- **QueryExecution**: Unique SQL execution record with UUID, SQL text, execution status (`RUNNING`, `COMPLETED`, `FAILED`), latency (`ms`), row count, and error diagnostics. Broadcasted in real-time over WebSockets to `apps/api` and persisted in PostgreSQL.

---

## 🚀 Quick Start Guide

### 1. Start PostgreSQL Database
```bash
npm run db:up
```

### 2. Start Rust Backend API (`apps/api`)
```bash
npm run dev:api
```
*Axum REST API listening at `http://localhost:4000`, WebSockets at `ws://localhost:4000/ws/workspaces/:id`*

### 3. Start React Frontend Web App (`apps/web`)
```bash
npm run dev:web
```
*Frontend running live at `http://localhost:5173`*
