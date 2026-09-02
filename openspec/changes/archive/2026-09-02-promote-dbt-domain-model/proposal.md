## Why

Currently, while `apps/api/src/domain/dbt/` contains individual validation helpers (`DbtModelDefinition`, `DbtTestConfig`, and status enums), the full entity lifecycle of dbt transformations—including `DbtProject` aggregate rules, `DbtProjectRevision` manifest snapshots, and `DbtMaterializationRun` state transitions—is modeled as flat DTOs (`DbtProjectRecord`, `DbtModelRecord`, `DbtMaterializationRunRecord`) across `apps/api/src/application/ports/` and procedural services.

Promoting `DbtProject` as an aggregate root alongside `DbtModel`, `DbtProjectRevision`, and `DbtMaterializationRun` consolidates model compilation rules, revision immutability, and materialization state machines within the domain layer.

## What Changes

- **Create `apps/api/src/domain/dbt/` Rich Domain Entities**:
  - `project.rs`: `DbtProject` aggregate root managing models, names, and revision generation.
  - `model.rs`: `DbtModel` entity with SQL validation and test configurations.
  - `revision.rs`: `DbtProjectRevision` value object encapsulating compiled model snapshots and manifest hashes.
  - `run.rs`: `DbtMaterializationRun` entity with guarded status transitions (`start`, `complete`, `fail`, `cancel`).
  - `status.rs`: Re-export and maintain `DbtMaterializationStatus` and `DbtRevisionStatus`.
  - `mod.rs`: Re-export all dbt domain models.
- **Refactor Application & Ports**:
  - Update `DbtProjectRepository` and `DbtMaterializationRepository` traits in `apps/api/src/application/ports/dbt/` to return rich domain types.
  - Update `apps/api/src/application/dbt.rs`, `dbt_materialization.rs`, and `dbt_lake_promotion.rs` to orchestrate with `DbtProject` and `DbtMaterializationRun`.
  - Update `PostgresDbtProjectRepository` and `PostgresDbtMaterializationRepository` to map to/from domain entities.
- **Verification**:
  - Unit tests verifying model parsing, manifest generation, and run status transitions.
  - Run architecture boundary tests (`python3 apps/api/tests/verify_architecture_boundaries.py`).

## Capabilities

### New Capabilities
<!-- Internal domain model enhancement; no new external capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/domain/dbt/`, `apps/api/src/application/ports/dbt/`, `apps/api/src/application/dbt*.rs`, `apps/api/src/infrastructure/postgres/dbt_*.rs`.
- **APIs & MCP**: No changes to HTTP endpoints, OpenAPI schemas, or MCP tool definitions.
- **Database**: No migrations required; existing PostgreSQL tables (`dbt_projects`, `dbt_project_revisions`, `dbt_models`, `dbt_materialization_runs`) remain unchanged.
