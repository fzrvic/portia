## Context

See [proposal.md](proposal.md). `KaggleImportManager` and `GoogleDriveImportManager` currently own a duplicated `sqlx::query_scalar` against `raw_assets` before creating their respective import jobs. The Raw ingestion bounded context already has a `RawRepository` application port and a `PostgresRawRepository` adapter that owns other `raw_assets` queries, but it does not expose source-key lookup.

## Goals / Non-Goals

**Goals:**

- Make the Raw repository the sole owner of the `raw_assets` source-key existence query.
- Keep source-key uniqueness lookup workspace-scoped and preserve each provider's existing duplicate rejection message.
- Make the lookup injectable so import submission logic can be verified without PostgreSQL.

**Non-Goals:**

- Change source-key construction, add a database uniqueness constraint, or alter concurrent-submission behavior.
- Consolidate the Kaggle and Google Drive manager classes or redesign their job/outbox orchestration.
- Change Raw asset metadata, import-job state, provider APIs, HTTP/MCP contracts, Temporal identifiers, storage, or browser behavior.

## Decisions

### Add a provider-neutral lookup to the Raw repository port

Add a method such as `has_source_key(workspace_id, source_key) -> Result<bool, String>` to `application/ports/raw.rs`, implemented by `PostgresRawRepository` in `infrastructure/postgres/raw.rs`.

The method describes a Raw-asset persistence capability rather than a PostgreSQL operation or an external-provider concern. Its PostgreSQL adapter will contain the existing parameterized `SELECT EXISTS` query. `source_key` stays a string because its provider-prefixed construction remains local to the external import adapters and no additional domain invariant is introduced by this refactor.

Alternative considered: add an inherent helper only to `PostgresRawRepository`. This would remove the SQL from imports but retain concrete repository construction in import managers and leave no injectable seam. Extending the existing port is preferable because both managers need the same application-facing persistence capability.

### Inject the Raw repository into import submission managers

`KaggleImportManager` and `GoogleDriveImportManager` will depend on `Arc<dyn RawRepository>` for duplicate lookup, alongside their existing job repositories/outbox dependencies. Their constructors and application composition in `main.rs`, `lib.rs`, and any worker/bootstrap paths will receive the shared `PostgresRawRepository` adapter.

Each manager will construct the provider-prefixed key, call the port, map persistence failures to the current string error form, and retain its existing provider-specific rejection text when the lookup returns true. The managers will no longer import `sqlx` or execute SQL directly.

Alternative considered: put the entire duplicate rule in a new shared import service. That would broaden the change beyond extracting persistence and duplicate the existing provider submission orchestration; a focused port method is sufficient.

### Preserve current control-plane semantics

The lookup remains a read-only PostgreSQL control-plane operation before import-job creation. It has no transaction spanning source lookup, job creation, and outbox enqueue today; this change intentionally preserves that behavior. A concurrent duplicate submission can still pass both existence checks unless a future change introduces a schema-level constraint and compensation design.

There are no data-plane writes, cancellation paths, retries, migrations, or new external side effects introduced by the extraction.

## Risks / Trade-offs

- [A new method on the shared `RawRepository` port requires updating manual test doubles.] → Update every non-`mockall` implementation and use generated mocks in focused manager tests.
- [A check-then-create race remains possible.] → Preserve current behavior; address atomic uniqueness only as an explicitly scoped future behavior change.
- [Composition changes could accidentally create separate repository instances.] → Share the existing PostgreSQL-backed Raw repository through `Arc`; repository instances are lightweight pool holders, but one composition path makes dependencies explicit.

## Migration Plan

No database migration or data backfill is needed. Deploy as a backward-compatible code-only change. Rollback consists of reverting the application binary; no persisted state, workflow, storage, or protocol state needs recovery.
