## Context

See `proposal.md` for motivation. LearnSQL currently spans a React/Vite browser, a Rust/Axum API and worker, PostgreSQL control-plane state, S3-compatible Raw and Lake objects, local DuckDB and SQLite environment files, Temporal orchestration, and a Python dbt runner. The behavior being documented is distributed among domain and application modules, infrastructure adapters, routes, MCP handlers, migrations, integration verifiers, and operational documentation.

The baseline must distinguish stable product behavior from implementation detail. It also must preserve the existing dependency direction: domain concepts are provider-neutral; application services coordinate use cases through ports; HTTP, MCP, Temporal, PostgreSQL, DuckDB, SQLite, object storage, and the browser are adapters. Serialized HTTP/MCP responses, persisted JSON, database migrations, Temporal identifiers, and file layouts are compatibility boundaries even where the internal model is more strongly typed.

## Goals / Non-Goals

**Goals:**

- Establish one testable OpenSpec capability baseline for the currently observable system.
- Describe responsibilities using the project's domain terminology: Raw assets, Lake tables, datasets, environments, query executions, dbt projects/models/runs, and workspace refreshes.
- Record the architectural seams that explain behavior, especially control-plane versus data-plane ownership, provider-neutral domain models, durable orchestration, and compensation.
- Make HTTP and MCP parity explicit while keeping protocol-specific authentication, transport, task, and error semantics at their boundaries.
- Provide traceable validation work that can detect disagreement between the baseline and the implementation.

**Non-Goals:**

- Refactor, repair, or otherwise change application code as part of this documentation change.
- Normalize historical API shapes, rename Temporal workflows, alter storage layouts, or introduce migrations.
- Specify undocumented future behavior merely because it would be architecturally preferable.
- Treat backend drivers, SQL handles, physical paths, rollback tokens, framework objects, or Temporal SDK values as domain concepts.

## Decisions

### 1. Split the baseline by business capability

The specification is divided into ten capabilities rather than by deployment unit or source directory. Workspace management, Raw ingestion, the Lake catalog, dataset reconciliation, environments, query execution, and dbt transformation are business capabilities. Durable workflows and protocol interfaces document cross-cutting application and adapter contracts. The interactive SQL workbench captures the browser-visible composition of those use cases.

This makes future deltas local to the behavior they change and follows the project's DDD direction. A single monolithic `learnsql-platform` specification was considered, but it would obscure ownership and make unrelated changes conflict. A spec per Rust or TypeScript module was also considered, but that would encode implementation layout rather than stable capability boundaries.

### 2. Specify observable obligations; explain mechanics in the design

Capability specs use normative requirements for behavior that clients, operators, or adjacent bounded contexts can observe. Adapter choices and orchestration mechanics appear only where they are compatibility or correctness constraints, such as provider-specific dataset relation names, the 1,000-row preview limit, task queue names, the MCP synchronous window, stable environment files, and atomic replacement.

Copying every route or function into requirements was rejected because implementation details change more frequently than business behavior. Omitting all mechanics was also rejected because recovery, protocol compatibility, and data layout are central to current correctness.

### 3. Preserve layered ownership and explicit translations

The baseline assumes the following responsibility map:

```text
domain/
  workspace, Raw, Lake, dataset, schema, environment, query, dbt concepts

application/
  use cases, lifecycle coordination, validation composition, compensation
  ports for repositories, engines, object storage, provisioning, and workflows

infrastructure/
  PostgreSQL, DuckDB, SQLite, object storage, Temporal, import providers

routes/ and mcp/
  transport mapping, authentication, status codes, protocol errors

apps/web/
  browser state and presentation over backend-owned use cases
```

Provider-neutral names, schemas, memberships, refresh scopes, and statuses belong inward of infrastructure. Physical paths, database connections, interrupt handles, storage clients, and opaque swap receipts remain behind application ports. Translating at these boundaries keeps the domain testable and prevents persisted or transport representations from dictating domain behavior.

An adapter-centric specification was considered but rejected because it would make DuckDB, PostgreSQL, Temporal, or Axum appear to own business policy.

### 4. Model PostgreSQL as the control plane and files/objects as the data plane

PostgreSQL records identities, ownership, metadata, lifecycle states, revisions, lineage, outbox events, and stable locations. Raw and Lake payloads live in S3-compatible storage, while each query environment owns a stable local DuckDB or SQLite file. Application services coordinate changes across these stores and compensate partial progress.

This separation explains why a database transaction alone cannot make imports, Lake promotion, environment swaps, or workspace deletion atomic. Treating all persistence as a single repository abstraction was considered, but it would hide the externally visible recovery behavior and the need for staged replacement, backups, outbox acknowledgement, and cleanup.

### 5. Put durable orchestration around focused application use cases

Temporal owns durable scheduling, deterministic workflow identity, retry policy, heartbeat monitoring, and cancellation delivery. Application services own business lifecycles and multi-step compensation for ingestion, query-result saving, dbt promotion, environment provisioning, and workspace refresh. Activities remain thin translations between those concerns.

This division makes business failure paths unit-testable without a Temporal runtime and avoids embedding provider handles or workflow SDK types in the domain. Keeping complete business workflows in activity functions was considered but rejected because it couples policy to the orchestration adapter and makes compensation difficult to exercise independently.

### 6. Treat HTTP and MCP as peers over the same application boundary

Where HTTP and MCP expose the same operation, both call the same application use case and domain validation. HTTP retains its established routes, status codes, OpenAPI schemas, polling, and server-sent events. MCP retains bearer, host, and origin checks; resource URIs and templates; Streamable HTTP session behavior; durable task negotiation; and exact-name confirmation for destructive tools.

Making MCP a thin HTTP client was considered, but direct application composition avoids an unnecessary network hop and preserves protocol-specific errors. Implementing separate MCP business behavior was rejected because it would allow capability drift.

### 7. Use an evidence hierarchy for reverse engineering

Conflicts are resolved in this order: executable contract and domain tests; active route/application/workflow code; database constraints and migrations; current OpenAPI and MCP declarations; browser behavior; then README and operational documentation. A lower-ranked source can clarify intent but does not override working, tested behavior without review.

This guards against documenting stale prose as current behavior. Treating any single source as authoritative was considered but rejected because the project intentionally spreads contracts across protocol declarations, domain rules, persistence constraints, and recovery tests.

### 8. Establish the main baseline by archiving this documentation-only delta

The repository currently has no main OpenSpec capabilities, so each capability is represented as an added delta spec. After review and strict validation, this change can be archived to promote those files into `openspec/specs/`. Subsequent product work should then use focused ADDED, MODIFIED, or REMOVED deltas against that baseline.

Writing directly to the main specs was considered, but using the normal change lifecycle provides reviewable provenance and structural validation.

## Risks / Trade-offs

- **[Implementation quirks become permanent product promises]** → Require every normative statement to have evidence from active code, a contract, a migration constraint, or a test; phrase internal mechanics as design context unless compatibility depends on them.
- **[The implementation changes after the snapshot]** → Record this as a dated change, archive it promptly after review, and require future work to update the affected capability specs.
- **[A broad initial baseline is harder to review]** → Keep capabilities independently readable and validate them one by one before strict whole-change validation.
- **[HTTP and MCP coverage drifts]** → Cross-check route inventories, OpenAPI, MCP tool/resource declarations, and the existing Python contract verifiers together.
- **[Failure-path requirements are difficult to infer]** → Prefer application unit tests and existing disaster-recovery/integration verifiers as evidence for compensation, rollback, cancellation, and timeout behavior.
- **[Provider details leak into the domain]** → Limit provider-specific names and storage mechanics to explicit boundary requirements and keep shared concepts provider-neutral.
- **[Documentation-only tasks accidentally modify runtime behavior]** → Restrict this change to `openspec/`; any discovered defect or desired refactor must become a separate OpenSpec change.

## Migration Plan

1. Cross-check each capability against the active domain, application, infrastructure, transport, migration, UI, and test evidence listed in the tasks.
2. Run strict OpenSpec validation and correct structural or semantic defects in the planning artifacts.
3. Run non-mutating architecture and protocol contract verifiers to confirm the baseline has not missed an established boundary.
4. Review the delta specifications as a snapshot of current behavior.
5. Archive the approved change so its added capability specs become the main OpenSpec baseline.

There is no runtime deployment. Rollback consists of reverting or removing only the generated OpenSpec change before archival; after archival, revert the archival commit if the baseline must be withdrawn.
