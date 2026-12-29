# Portia desktop app removal plan

Make the hosted web app the only client built and distributed from the main branch. Treat the desktop app as paused. Keep a Git reference to the last desktop-capable revision so the app can be restored later, and preserve existing desktop workspace data on users' machines.

## Implementation

1. **Record a recovery point.** Record the last desktop-capable commit before removal in the removal PR. This plan was drafted against `ce3067bc5098478d21b66312925beb015df9e224`. Keep the removal in a dedicated commit so it can be reverted independently of later hosted changes.
2. **Switch the web entry point to the hosted app.** Render `App` directly in `apps/web/src/main.tsx` and remove `apps/web/src/desktop/`, including the Tauri client and offline Monaco setup. Remove `apps/web/tests/workspaceClient.test.mjs` and the `test:workspace` script, which exercise the desktop client. Keep the hosted Monaco editor and its browser workflow.
3. **Remove desktop builds and distribution.** Remove `apps/desktop/` (Tauri shell, Rust sidecar, frozen Python/dbt bundle, and packaging scripts), `.github/workflows/desktop-packaging.yml`, and the corresponding `desktop_support.py`, `test_desktop_*.py`, and `verify_desktop_*.py` files under `apps/api/tests/`. Regenerate the root npm lockfile after removing the desktop workspace and check that the diff drops the desktop link and Tauri dependencies without upgrading hosted packages. Check active docs and download entry points for desktop instructions. Historical Actions runs and downloaded installers can remain available under their existing retention terms.
4. **Keep the shared engine and verify container layout.** `apps/api/Cargo.toml` uses `../../crates/engine` for the DuckDB driver, query and schema types, job status, workspace validation, and dbt models and policy. Keep `crates/engine` and its tests intact during the pause, including its offline modules, to keep restoration small. Keep `apps/dbt-runner` as the hosted dbt executor. The current API Dockerfile copies the API manifest into a flat `/app` directory and omits the path dependency. Build against the baseline to confirm the issue, then address it in a separate commit if reproduced. Preserve the repository-relative `apps/api` and `crates/engine` layout in the builder, reconcile the dependency-cache step with that layout, and update the runtime copy paths for the API, worker, migrations, and templates. Both Compose services use this image.

## Compatibility and data

Preserve the public HTTP and OpenAPI contracts, SSE behavior, and MCP tools, resources, templates, schemas, capabilities, authentication, and transport. Desktop IPC is a separate delivery path. The hosted API, Temporal workflow and activity identifiers, database migrations, and storage layouts stay in place. Hosted SQLite imports and templates remain supported.

Keep desktop machine data under the existing `com.portia.desktop` app data directory, including local metadata, workspace databases, and dbt artifacts. Existing installed copies can still access their local workspaces. Users who need that data in the hosted app during the pause can import supported files through the existing Raw import flow. A full desktop workspace transfer is outside the scope of this removal.

## Verification before merge

- **Web and dependencies.** Run `npm ci` from a clean checkout, then `npm run build:web` and `npm --prefix apps/web run lint`. Confirm the production bundle excludes `DesktopWorkbench` and Tauri IPC and that the lockfile has no desktop workspace or Tauri packages. Smoke-test opening a hosted workspace, loading its schema, submitting SQL, displaying results, and receiving a query-history update.
- **Unit and architecture tests.** Run `cargo test --locked --manifest-path crates/engine/Cargo.toml --lib`, `cargo test --locked --manifest-path apps/api/Cargo.toml --all-targets`, and `python3 apps/api/tests/verify_architecture_boundaries.py`. Reuse the existing tests for workspace name validation, schema and query result serialization, read-only query enforcement, dbt policy, and error handling. Directly run the shared engine tests because the desktop workflow currently supplies that coverage. The removal changes build targets and the web entry point, so the clean build and browser smoke test cover those changes.
- **Hosted stack.** Run `docker compose build web api worker` with the required Compose settings and exercise the stack with PostgreSQL, Temporal, RustFS, and the dbt runner. Use the existing Python verifiers under `apps/api/tests/` to check HTTP and MCP discovery and query behavior, as well as hosted import and dbt behavior. Record prerequisite-dependent checks that could not run and distinguish pre-existing failures from regressions.
- **Distribution.** Confirm the default branch has no desktop packaging workflow or active installer links. Previous run artifacts can expire on their existing schedule.

## Restore desktop later

Revert the isolated removal commit or restore the desktop paths from the recorded Git reference. Reconcile them with the current web and engine interfaces and regenerate the npm lockfile. Run the macOS and Windows packaging workflows, including a check that the restored app opens an existing local workspace, before publishing new installers.
