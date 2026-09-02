## 1. Raw Assets Domain Models

- [x] 1.1 Create `apps/api/src/domain/raw_assets/name.rs` and `format.rs` with `RawAssetName` and `RawAssetFormat` value objects; verify with unit tests.
- [x] 1.2 Create `apps/api/src/domain/raw_assets/provider.rs` defining `ImportProvider` enum; verify with unit tests.
- [x] 1.3 Create `apps/api/src/domain/raw_assets/file.rs` and `asset.rs` defining `RawFile` entity and `RawAsset` aggregate root with archive invariants; verify with unit tests.
- [x] 1.4 Export all models in `apps/api/src/domain/raw_assets/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::raw_assets::`.

## 2. Ports and Application Integration

- [x] 2.1 Update `apps/api/src/application/ports/raw.rs` and `raw_job.rs` traits to use `RawAsset`, `RawFile`, and `ImportProvider`.
- [x] 2.2 Update `apps/api/src/application/raw_asset.rs` and `raw_import/` services to orchestrate with `RawAsset` domain aggregates.
- [x] 2.3 Update `apps/api/src/infrastructure/postgres/raw.rs` mapping to/from `RawAsset` domain models.

## 3. Architecture and Suite Verification

- [x] 3.1 Verify zero forbidden framework/storage imports in `domain/raw_assets/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets` and `python3 apps/api/tests/verify_task_projection_contract.py`.
