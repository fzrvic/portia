## 1. Port and Repository Refactoring

- [x] 1.1 Remove `workspace_ids()` from `EnvironmentRepository` trait in `apps/api/src/application/ports/environment.rs`.
- [x] 1.2 Remove `workspace_ids()` from `PostgresEnvironmentRepository` in `apps/api/src/infrastructure/postgres/environment.rs`.

## 2. Application Service Updates

- [x] 2.1 Update `EnvironmentProvisioningService` in `apps/api/src/application/environment_provisioning.rs` to hold `workspace_repo: Arc<dyn WorkspaceRepository>` and use `workspace_repo.list()` in `reconcile_legacy_environments`.
- [x] 2.2 Update callers and constructors in `main.rs`, `workspace.rs`, `environment.rs`, and tests.

## 3. Verification

- [x] 3.1 Verify architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
