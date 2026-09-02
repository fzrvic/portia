## Why

Currently, the Lake domain module (`apps/api/src/domain/lake.rs`) contains only `LakeTableName`, `ImportedLakeTable`, and `DatasetTableMembership`, while the complete representation of a Lake Table, its status, and its producer lineage (`Query`, `RawFile`, `DbtModel`) are modeled as flat DTOs (`LakeTableRecord`, `LakeTableOriginRecord`) in `apps/api/src/application/ports/lake.rs` and queried with stringly-typed SQL logic.

Promoting `LakeTable` into a domain aggregate root alongside a strongly-typed `LakeProducer` origin enum unifies table identity, schema, lineage, and lifecycle rules (such as deletion preconditions and origin validation) in the domain layer.

## What Changes

- **Create `apps/api/src/domain/lake/` Module Structure**:
  - `name.rs`: `LakeTableName` identifier and table name normalization logic.
  - `origin.rs`: `LakeProducer` lineage enum (`RawFile`, `QueryExport`, `DbtModel`) with structured producer references.
  - `status.rs`: `LakeTableStatus` enum (`Active`, `Archived`, `Deleted`).
  - `table.rs`: `LakeTable` aggregate root encapsulating table ID, workspace ID, name, schema, origin, and row count.
  - `refresh_scope.rs`: Move and re-export `LakeRefreshScope` and `LakeChange`.
  - `mod.rs`: Re-export domain lake types and transitional aliases.
- **Refactor Application Ports & Infrastructure**:
  - Update `LakeRepository` in `apps/api/src/application/ports/lake.rs` and application services (`apps/api/src/application/lake.rs`, `apps/api/src/application/lake_ingestion.rs`, `apps/api/src/application/dbt_lake_promotion.rs`) to use the rich `LakeTable` domain aggregate.
  - Update `apps/api/src/infrastructure/postgres/lake.rs` to map between PostgreSQL rows and `LakeTable` domain models.
- **Verification**:
  - Add domain unit tests for `LakeTable` construction, producer invariants, and table normalization.
  - Run architecture boundary and contract tests (`cargo test --all-targets`, `python3 apps/api/tests/verify_architecture_boundaries.py`).

## Capabilities

### New Capabilities
<!-- Internal domain model enhancement; no new external capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/domain/lake/`, `apps/api/src/application/ports/lake.rs`, `apps/api/src/application/lake.rs`, `apps/api/src/infrastructure/postgres/lake.rs`.
- **APIs & MCP**: No changes to HTTP API endpoints, OpenAPI documentation, or MCP tool contracts.
- **Database**: No schema migrations required; existing PostgreSQL tables (`lake_tables`, `lake_table_origins`) remain unchanged.
