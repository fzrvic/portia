## Why

In `PostgresLakeRepository`, three methods currently violate Domain-Driven Design and repository boundaries by reaching into foreign bounded contexts:
1. `create_lake_table_from_query_parquet`: Directly executes `INSERT` statements into `raw_assets` and `raw_files` tables (Raw Ingestion bounded context) before inserting into `lake_tables` and `lake_table_origins`.
2. `cleanup_query_table`: Directly executes `DELETE` statements against `raw_files` and `raw_assets` tables.
3. `get_completed_query_execution_info`: Directly executes `SELECT` statements against `query_executions` table (Query Execution bounded context).

In addition, validation of completed query executions and data environment resolution is duplicated between `routes/lake.rs`, `mcp/tools/lake.rs`, and `SaveQueryResultToLake`.

## What Changes

- Refactor application service `SaveQueryResultToLake` (or `SaveQueryResultApplicationService`) to inject `QueryExecutionRepository` and `RawRepository` alongside `LakeRepository`, `LakeCatalogManager`, and `RawStorageManager`.
- In `SaveQueryResultToLake`:
  - Validate completed editor queries using `QueryExecutionRepository::get`.
  - Resolve environment and database path via `EnvironmentRepository::find`.
  - Create the Raw asset and files via `RawRepository::create_raw_asset`.
  - Create the Lake table and origin via a simple `LakeRepository::create_lake_table` method.
  - Handle multi-step compensation via `LakeRepository::delete_lake_table`, `RawRepository::delete_raw_asset`, and `catalog.drop_table`.
- Remove cross-context methods (`create_lake_table_from_query_parquet`, `cleanup_query_table`, `get_completed_query_execution_info`) from `LakeRepository` trait and `PostgresLakeRepository`.
- Simplify `routes/lake.rs` and `mcp/tools/lake.rs` to delegate query validation and environment extraction to the application service.

## Capabilities

### New Capabilities
<!-- None: Pure architectural refactor -->

### Modified Capabilities
<!-- None: Pure architectural refactor -->

## Impact

- **Affected Modules**:
  - `apps/api/src/application/save_query_result.rs`
  - `apps/api/src/application/lake.rs`
  - `apps/api/src/application/ports/lake.rs`
  - `apps/api/src/infrastructure/postgres/lake.rs`
  - `apps/api/src/routes/lake.rs`
  - `apps/api/src/mcp/tools/lake.rs`
- **External Contracts**:
  - `POST /api/workspaces/{id}/lake/query-tables` and `save_query_as_lake_table` MCP tool schemas and responses remain 100% backward-compatible.
- **Database**: Zero schema changes or migrations.
