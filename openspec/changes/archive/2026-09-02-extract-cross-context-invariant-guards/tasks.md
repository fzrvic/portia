## 1. Port and Repository Changes

- [x] 1.1 Add `find_referencing_dataset_names` to `DatasetRepository` trait in `apps/api/src/application/ports/dataset.rs` and implement in `apps/api/src/infrastructure/postgres/dataset.rs`.
- [x] 1.2 Add `is_raw_asset_referenced` to `LakeRepository` trait in `apps/api/src/application/ports/lake.rs` and implement in `apps/api/src/infrastructure/postgres/lake.rs`.
- [x] 1.3 Simplify `PostgresLakeRepository::delete_lake_table` in `apps/api/src/infrastructure/postgres/lake.rs` to execute only lake table and origin deletion, and `PostgresRawRepository::delete_raw_asset` in `apps/api/src/infrastructure/postgres/raw.rs` to execute only raw asset and file deletion.

## 2. Application Service Guard Orchestration

- [x] 2.1 Update `LakeApplicationService` in `apps/api/src/application/lake.rs` to inject `DatasetRepository`, evaluate dataset reference invariant on `delete_table`, and add unit tests covering blocked vs allowed deletions.
- [x] 2.2 Update `RawAssetApplicationService` in `apps/api/src/application/raw_asset.rs` to inject `LakeRepository`, evaluate data lake reference invariant on `delete_asset`, and add unit tests covering blocked vs allowed deletions.
- [x] 2.3 Update DI and application service creation in `apps/api/src/lib.rs` and `apps/api/src/main.rs`.

## 3. Verification

- [x] 3.1 Verify zero architecture boundary violations with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
