## 1. Domain Workspace Models

- [x] 1.1 Create `apps/api/src/domain/workspaces/user.rs` defining `User` entity; verify with unit tests.
- [x] 1.2 Create `apps/api/src/domain/workspaces/workspace.rs` defining `Workspace` aggregate root with slug generation and validation invariants; verify with unit tests.
- [x] 1.3 Create `apps/api/src/domain/workspaces/engine.rs`, `storage.rs`, `details.rs`, and `deletion.rs` defining `QueryEngine`, `StorageLocation`, `WorkspaceDetails`, and `WorkspaceDeletionInventory`; verify with unit tests.
- [x] 1.4 Export all workspace models in `apps/api/src/domain/workspaces/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::workspaces::`.

## 2. Direct Domain Ports and Application Migration

- [x] 2.1 Update `apps/api/src/application/ports/workspace.rs` to use direct domain types in `WorkspaceRepository` and `WorkspaceStorageCleaner` traits, eliminating `*Record` structs while providing type aliases.
- [x] 2.2 Update `apps/api/src/infrastructure/postgres/workspace.rs` to map PostgreSQL rows directly to domain models.
- [x] 2.3 Update `apps/api/src/application/workspace.rs` and route handlers to orchestrate with domain workspace models.

## 3. Architecture and Verification

- [x] 3.1 Verify zero forbidden framework/persistence imports in `domain/workspaces/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
