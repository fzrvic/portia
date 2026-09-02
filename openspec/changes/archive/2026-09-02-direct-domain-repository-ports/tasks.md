## 1. Dataset Repository Domain Migration

- [x] 1.1 Update `apps/api/src/application/ports/dataset.rs` to use `Dataset` and `DatasetName` in `DatasetRepository` trait methods.
- [x] 1.2 Update `apps/api/src/infrastructure/postgres/dataset.rs` to construct `Dataset` aggregates directly from `DatasetRow`.
- [x] 1.3 Update `apps/api/src/application/dataset.rs` and routes/MCP callers to use `Dataset` directly, removing `DatasetRecord`.

## 2. Lake Repository Domain Migration

- [x] 2.1 Update `apps/api/src/application/ports/lake.rs` to use `LakeTable` and `LakeTableName` in `LakeRepository` trait methods.
- [x] 2.2 Update `apps/api/src/infrastructure/postgres/lake.rs` to construct `LakeTable` aggregates directly from `LakeTableRow`.
- [x] 2.3 Update `apps/api/src/application/lake.rs` and routes/MCP callers to use `LakeTable` directly, removing `LakeTableRecord`.

## 3. Raw Repository Domain Migration

- [x] 3.1 Update `apps/api/src/application/ports/raw.rs` to use `RawAsset` and `RawFile` in `RawRepository` trait methods.
- [x] 3.2 Update `apps/api/src/infrastructure/postgres/raw.rs` to construct `RawAsset` and `RawFile` entities directly from Postgres rows.
- [x] 3.3 Update `apps/api/src/application/raw_asset.rs` and callers to use `RawAsset` directly, removing `RawAssetRecord` and `RawFileRecord`.

## 4. Verification and Architectural Boundaries

- [x] 4.1 Verify zero forbidden framework/persistence imports with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 4.2 Run complete test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets` and `python3 apps/api/tests/verify_task_projection_contract.py`.
