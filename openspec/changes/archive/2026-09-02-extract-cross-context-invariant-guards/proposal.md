## Why

Currently, cross-context invariant checking is performed via raw SQL join/subquery logic embedded directly inside PostgreSQL repository adapters:
1. `PostgresLakeRepository::delete_lake_table` queries the `datasets` and `dataset_tables` tables to verify if a lake table is referenced before deletion.
2. `PostgresRawRepository::delete_raw_asset` queries the `lake_tables` table to verify if any raw files are actively referenced in the data lake.

This creates architectural coupling between persistence adapters across bounded contexts (Lake depending on Dataset tables, Raw Assets depending on Lake tables) and prevents isolated unit testing of business validation rules without spinning up PostgreSQL.

## What Changes

- Extract the dataset reference check from `PostgresLakeRepository::delete_lake_table` to `LakeApplicationService::delete_table`, utilizing `DatasetRepository::list` or a focused port query.
- Extract the data lake file reference check from `PostgresRawRepository::delete_raw_asset` to `RawAssetApplicationService::delete_asset`, utilizing `LakeRepository`.
- Keep repository methods focused purely on their single-aggregate persistence operations (`delete_lake_table` deletes the lake table and origins, `delete_raw_asset` deletes the raw files and assets).
- Add unit tests in `LakeApplicationService` and `RawAssetApplicationService` asserting invariant validation and error paths using mock repositories.

## Capabilities

### New Capabilities
<!-- None: Pure architectural refactor -->

### Modified Capabilities
<!-- None: Pure architectural refactor -->

## Impact

- **Affected Modules**:
  - `apps/api/src/application/lake.rs`
  - `apps/api/src/application/raw_asset.rs`
  - `apps/api/src/application/ports/lake.rs`
  - `apps/api/src/application/ports/raw.rs`
  - `apps/api/src/infrastructure/postgres/lake.rs`
  - `apps/api/src/infrastructure/postgres/raw.rs`
- **External Contracts**:
  - HTTP, MCP, and OpenAPI error responses remain 100% identical (e.g. `"Cannot delete lake table '...' because it is referenced by dataset(s): ..."` and `"Cannot delete asset because its files are still in the data lake"`).
- **Database/Migrations**: Zero database schema changes or migrations required.
