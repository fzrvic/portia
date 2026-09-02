## Why

`apps/api/src/application/ports/environment.rs` currently defines `DataEnvironmentRecord` as an anemic DTO, while `apps/api/src/domain/environments.rs` defines `ProviderType` and `TableSchema`. The aggregate entity `DataEnvironment` is missing from the domain layer, resulting in procedural provider checks and manual JSON serialization across services and routes.

Promoting `DataEnvironment` to a dedicated rich domain aggregate root in `apps/api/src/domain/environments/` encapsulates provider invariants (such as DuckDB vs SQLite database filenames, default engine/storage types, and config update validation) and eliminates `DataEnvironmentRecord` from `EnvironmentRepository`.

## What Changes

- **Create `apps/api/src/domain/environments/` Module**:
  - `aggregate.rs`: `DataEnvironment` aggregate root entity with constructor validation, provider-specific database file helpers, and config update methods.
  - `provider.rs`: `ProviderType` enum (`DuckDb`, `Sqlite`) and invariant methods.
  - `schema.rs`: `TableSchema` and `ColumnSchema` value objects.
  - `mod.rs`: Export all environment models and update `domain/mod.rs`.
- **Direct Domain Port in `application/ports/environment.rs`**:
  - Update `EnvironmentRepository` trait to accept and return `DataEnvironment` directly, eliminating `DataEnvironmentRecord` while maintaining type aliases for backwards compatibility.
- **Infrastructure & Adapters**:
  - Update `infrastructure/postgres/environment.rs` to map PostgreSQL rows directly to `DataEnvironment`.
  - Update `application/environment.rs`, `application/environment_provisioning.rs`, and delivery routes to orchestrate directly with domain models.

## Capabilities

### New Capabilities
<!-- Pure internal domain refactoring; no new capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/domain/environments/`, `apps/api/src/application/ports/environment.rs`, `apps/api/src/infrastructure/postgres/environment.rs`, `apps/api/src/application/environment.rs`.
- **APIs & MCP**: No changes to HTTP endpoints or MCP tools.
- **Database**: No database migrations required.
