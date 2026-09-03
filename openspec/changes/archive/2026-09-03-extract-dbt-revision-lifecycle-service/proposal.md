## Why

Currently, dbt project model mutations and revision publishing logic are tightly coupled in monolithic repository methods across `apps/api/src/application/ports/dbt/project.rs` and `apps/api/src/infrastructure/postgres/dbt_project.rs`:
- `create_and_publish_model`
- `update_and_publish_model`
- `delete_and_publish_model`

Each method duplicates SQL transaction setup, model mutation handling, model revision pointer updates, revision status transitions (`DRAFT` -> `PUBLISHED`), and project `current_revision_id` updates. In addition, initial revision creation is hardcoded directly inside `PostgresDbtProjectRepository::create_project`.

This creates boilerplate duplication, obscures domain-level revision lifecycle invariants, and limits testability.

## What Changes

- Introduce a domain-level `DbtModelMutation` enum in `domain/dbt/` representing `Create`, `Update`, and `Delete` operations on models.
- Add lifecycle methods and domain factories to `DbtProjectRevision` (`initial`, `draft`, `publish`).
- Unify `create_and_publish_model`, `update_and_publish_model`, and `delete_and_publish_model` on `DbtProjectRepository` into a single, cohesive transactional port method: `apply_model_mutation_and_publish_revision`.
- Update `DbtProjectApplicationService` in `apps/api/src/application/dbt.rs` to orchestrate file copy-on-write alongside the unified port method.
- Add unit tests in `apps/api/src/application/dbt.rs` verifying model mutations, publishing, and draft compensation using test doubles.

## Capabilities

### New Capabilities
<!-- None: Pure architectural refactor -->

### Modified Capabilities
<!-- None: Pure architectural refactor -->

## Impact

- **Affected Modules**:
  - `apps/api/src/domain/dbt/`
  - `apps/api/src/application/ports/dbt/project.rs`
  - `apps/api/src/infrastructure/postgres/dbt_project.rs`
  - `apps/api/src/application/dbt.rs`
- **External Contracts**:
  - HTTP routes (`POST/PUT/DELETE /api/workspaces/{id}/dbt/projects/{id}/models`), MCP tools, and OpenAPI schemas remain 100% backward-compatible.
- **Database**: Zero database schema changes or migrations.
