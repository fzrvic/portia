## 1. Domain Environment Models

- [x] 1.1 Create `apps/api/src/domain/environments/provider.rs` and `schema.rs` defining `ProviderType`, `TableSchema`, and `ColumnSchema`; verify with unit tests.
- [x] 1.2 Create `apps/api/src/domain/environments/aggregate.rs` defining `DataEnvironment` aggregate root with constructor validation and path helpers; verify with unit tests.
- [x] 1.3 Export all environment models in `apps/api/src/domain/environments/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::environments::`.

## 2. Direct Domain Ports and Application Migration

- [x] 2.1 Update `apps/api/src/application/ports/environment.rs` to use `DataEnvironment` directly in `EnvironmentRepository` trait methods, eliminating `DataEnvironmentRecord` while providing type aliases.
- [x] 2.2 Update `apps/api/src/infrastructure/postgres/environment.rs` to map PostgreSQL rows directly to `DataEnvironment`.
- [x] 2.3 Update `apps/api/src/application/environment.rs`, `environment_provisioning.rs`, and routes to orchestrate with `DataEnvironment`.

## 3. Architecture and Verification

- [x] 3.1 Verify zero forbidden framework/persistence imports in `domain/environments/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
