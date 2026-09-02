## Context

See proposal.md - Why.

Currently:
1. `PostgresLakeRepository::delete_lake_table` executes cross-table queries into `datasets` and `dataset_tables` to check if any dataset in the workspace references the lake table before proceeding with deletion.
2. `PostgresRawRepository::delete_raw_asset` executes cross-table queries into `lake_tables` to check if any file in the raw asset is referenced by a data lake table before proceeding with deletion.

These invariant checks are domain business validations that belong in the application services (`LakeApplicationService` and `RawAssetApplicationService`).

## Goals / Non-Goals

**Goals:**
- Provide `DatasetRepository::find_dataset_names_referencing_lake_table(workspace_id, lake_table_id) -> Result<Vec<String>, String>` or similar focused query port method.
- Provide `LakeRepository::raw_asset_referenced_in_lake(workspace_id, asset_id) -> Result<bool, String>` or similar focused query port method.
- Move invariant evaluation and error formatting (`"Cannot delete lake table ... because it is referenced by dataset(s): ..."`) into `LakeApplicationService::delete_table`.
- Move invariant evaluation and error formatting (`"Cannot delete asset because its files are still in the data lake"`) into `RawAssetApplicationService::delete_asset`.
- Make `PostgresLakeRepository::delete_lake_table` and `PostgresRawRepository::delete_raw_asset` focus strictly on their single bounded context persistence deletions.
- Inject necessary repository ports (`DatasetRepository` into `LakeApplicationService`, `LakeRepository` into `RawAssetApplicationService`) via `AppState` / DI.

**Non-Goals:**
- Changing HTTP routes, MCP tool behavior, or API error message wording.
- Modifying underlying PostgreSQL schema or migrations.

## Decisions

### Decision 1: Focused Port Query Methods
- Instead of letting repositories query other domain tables directly via raw joins in deletion methods, explicit port methods provide query capabilities:
  - `DatasetRepository::find_referencing_dataset_names(workspace_id: Uuid, table_id: Uuid) -> Result<Vec<String>, String>`
  - `LakeRepository::is_raw_asset_referenced(workspace_id: Uuid, asset_id: Uuid) -> Result<bool, String>`
- *Alternative considered*: Having `LakeApplicationService` fetch all datasets with `list()` and filter in-memory. *Rejected* because a dedicated query is much more efficient and avoids transferring full dataset schemas over the wire.

### Decision 2: Injecting Repository Dependencies
- `LakeApplicationService` takes optional/required `Arc<dyn DatasetRepository>` to evaluate the dataset guard rule.
- `RawAssetApplicationService` takes optional/required `Arc<dyn LakeRepository>` to evaluate the lake table guard rule.
- Unit tests in `application/lake.rs` and `application/raw_asset.rs` use mock repositories to thoroughly test both success and blocked-by-reference failure paths without database dependency.

## Risks / Trade-offs

- [Risk] Concurrency race between reference check and deletion.
  → *Mitigation*: PostgreSQL foreign key constraints / database integrity remain intact as safety nets, but domain-level validation and error messages are handled cleanly in application services.

## Migration Plan

1. Add query methods to `DatasetRepository` and `LakeRepository` traits and Postgres implementations.
2. Update `LakeApplicationService` and `RawAssetApplicationService` constructors and deletion methods.
3. Simplify `PostgresLakeRepository::delete_lake_table` and `PostgresRawRepository::delete_raw_asset`.
4. Update `AppState` wiring in `lib.rs` / `main.rs`.
5. Run unit tests and boundary verifiers.
