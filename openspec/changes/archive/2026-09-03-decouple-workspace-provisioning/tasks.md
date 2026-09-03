## 1. Port & Repository Refactoring

- [x] 1.1 Add `create_workspace`, `create_query_engine`, `create_storage`, and `create_user` to `WorkspaceRepository` trait in `apps/api/src/application/ports/workspace.rs`, removing `create_for_user`, `create_for_default_user`, and `seed_default_data`.
- [x] 1.2 Implement the CRUD methods in `PostgresWorkspaceRepository` in `apps/api/src/infrastructure/postgres/workspace.rs` and remove the legacy multi-entity methods.

## 2. Application Service Orchestration

- [x] 2.1 Update `WorkspaceApplicationService` in `apps/api/src/application/workspace.rs` to orchestrate default engine and storage creation with compensation in `create_workspace`.
- [x] 2.2 Add `seed_default_data` to `WorkspaceApplicationService` and update `apps/api/src/main.rs`.
- [x] 2.3 Update test fakes and unit tests in `application/workspace.rs`.

## 3. Verification

- [x] 3.1 Verify architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
