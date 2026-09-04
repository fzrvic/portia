## 1. Raw source-key repository boundary

- [x] 1.1 Extend `RawRepository` with a workspace-scoped source-key existence operation, update all required test doubles, and verify `cargo test --manifest-path apps/api/Cargo.toml --lib` compiles and passes.
- [x] 1.2 Implement the operation in `PostgresRawRepository`, moving the existing parameterized `raw_assets` `SELECT EXISTS` query there, and verify no `sqlx::query*` invocation remains in `apps/api/src/infrastructure/imports/` for source-key lookup.

## 2. External import delegation

- [x] 2.1 Inject the Raw repository into `KaggleImportManager` and `GoogleDriveImportManager` through application composition, replace their direct SQL checks with the port call, and verify the API binary and worker composition compile.
- [x] 2.2 Add or update focused Rust tests using a mock Raw repository to verify each manager rejects an existing provider source key with its current provider-specific message and propagates lookup failures; verify with `cargo test --manifest-path apps/api/Cargo.toml --lib`.

## 3. Boundary and regression verification

- [x] 3.1 Run `python3 apps/api/tests/verify_architecture_boundaries.py` and confirm imports no longer own PostgreSQL query execution while the application port remains framework-free.
- [x] 3.2 Run `cargo test --manifest-path apps/api/Cargo.toml --all-targets`; confirm no HTTP/OpenAPI, MCP, Temporal, migration, storage, or browser test change is required because observable behavior and contracts are unchanged.
