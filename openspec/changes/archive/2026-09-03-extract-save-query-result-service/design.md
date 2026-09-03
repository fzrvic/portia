## Context

See proposal.md - Why.

## Goals / Non-Goals

**Goals:**
- Eliminate cross-context queries on `raw_assets`, `raw_files`, and `query_executions` from `LakeRepository` and `PostgresLakeRepository`.
- Provide focused CRUD methods on `LakeRepository`:
  ```rust
  async fn create_lake_table(
      &self,
      workspace_id: Uuid,
      name: &str,
      source_table_name: Option<&str>,
      raw_file_id: Option<Uuid>,
      origin: LakeProducer,
      row_count: i64,
      schema_json: serde_json::Value,
  ) -> Result<LakeTable, String>;
  ```
- Eliminate `cleanup_query_table`, `get_completed_query_execution_info`, and `create_lake_table_from_query_parquet` from `LakeRepository`.
- Move multi-store coordination and explicit compensation to `SaveQueryResultToLake`:
  1. Validate execution with `query_execution_repo`.
  2. Validate environment with `environment_repo`.
  3. Export parquet via `LakeCatalogManager`.
  4. Create raw asset and file via `RawRepository`.
  5. Create lake table and origin via `LakeRepository`.
  6. Upload parquet via `RawStorageManager`.
  7. On error, compensate by dropping catalog table, deleting lake table, deleting raw asset, and purging staging dir.

**Non-Goals:**
- Modifying the underlying tables or schema in PostgreSQL.
- Changing DuckDB / SQLite export format or S3 object storage layout.

## Decisions

### Decision 1: Explicit Composition in Application Layer
Rather than a monolithic repository method doing multi-table writes across 4 tables in 2 contexts, the application service explicitly coordinates `RawRepository` and `LakeRepository`.

### Decision 2: Standardized Lake Table Creation Port
`LakeRepository::create_lake_table` is a generic creation method for Lake tables that inserts into `lake_tables`, `lake_table_origins`, and writes a `LakeChangeEvent` to `lake_change_outbox`. It has zero knowledge of `raw_assets`.

### Decision 3: Unified Query Execution Validation in Application Service
Routes and MCP handlers pass `execution_id` to `SaveQueryResultToLake::save`, which validates that the execution is `COMPLETED`, `EDITOR`, and has an active data environment.

## Risks / Trade-offs

- [Risk] Compensation on failure: If `RawStorageManager::upload_asset` fails after both `raw_repo` and `lake_repo` records are committed, partial state could remain if compensation fails.
  → *Mitigation*: The application service calls `lake_repo.delete_lake_table` and `raw_repo.delete_raw_asset` in sequence within `compensate`, matching existing compensation semantics.

## Migration Plan

1. Add `create_lake_table` to `LakeRepository` trait and implement in `PostgresLakeRepository`.
2. Update `SaveQueryResultToLake` to inject `QueryExecutionRepository` and `RawRepository`.
3. Update `routes/lake.rs` and `mcp/tools/lake.rs` to call the updated service.
4. Remove `create_lake_table_from_query_parquet`, `cleanup_query_table`, and `get_completed_query_execution_info` from `LakeRepository`.
5. Run unit tests and boundary verifiers.
