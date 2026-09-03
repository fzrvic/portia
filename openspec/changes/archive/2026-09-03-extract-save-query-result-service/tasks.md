## 1. Port & Repository Refactoring

- [x] 1.1 Add `create_lake_table` to `LakeRepository` trait in `apps/api/src/application/ports/lake.rs`.
- [x] 1.2 Implement `create_lake_table` in `PostgresLakeRepository` in `apps/api/src/infrastructure/postgres/lake.rs`.
- [x] 1.3 Remove `create_lake_table_from_query_parquet`, `cleanup_query_table`, and `get_completed_query_execution_info` from `LakeRepository` and `PostgresLakeRepository`.

## 2. Application Service Orchestration

- [x] 2.1 Update `SaveQueryResultToLake` in `apps/api/src/application/save_query_result.rs` to orchestrate `QueryExecutionRepository`, `EnvironmentRepository`, `RawRepository`, `LakeCatalogManager`, and `LakeRepository` with explicit compensation.
- [x] 2.2 Update `LakeApplicationService` in `apps/api/src/application/lake.rs` and its fakes/tests to support the refactored dependencies.
- [x] 2.3 Update `routes/lake.rs` and `mcp/tools/lake.rs` to use the unified application service method.

## 3. Verification

- [x] 3.1 Verify architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
