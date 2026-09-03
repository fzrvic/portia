## Context

See proposal.md - Why.

## Goals / Non-Goals

**Goals:**
- Provide `DbtModelMutation` enum in `domain/dbt/model.rs` (or `mutation.rs`):
  ```rust
  pub enum DbtModelMutation {
      Create {
          name: String,
          path: String,
          lake_table_name: String,
          test_definitions: serde_json::Value,
      },
      Update {
          model_id: Uuid,
          name: String,
          path: String,
          lake_table_name: String,
          test_definitions: serde_json::Value,
      },
      Delete {
          model_id: Uuid,
      },
  }
  ```
- Consolidate model mutation + revision publication in `DbtProjectRepository`:
  ```rust
  async fn apply_model_mutation_and_publish_revision(
      &self,
      workspace_id: Uuid,
      project_id: Uuid,
      draft_revision_id: Uuid,
      mutation: DbtModelMutation,
  ) -> Result<Option<DbtModel>, DbtRepositoryError>;
  ```
- Refactor `DbtProjectApplicationService::create_model`, `update_model`, and `delete_model` to use `apply_model_mutation_and_publish_revision`.

**Non-Goals:**
- Removing the single-transaction guarantee in PostgreSQL that ensures model changes and revision publication succeed or fail atomically.
- Changing S3/local file storage prefix layouts for dbt models.

## Decisions

### Decision 1: Unified Mutation Dispatch in PostgreSQL Adapter
- Instead of maintaining three nearly identical transactional methods with copy-pasted `publish_model_revision` logic, a single `apply_model_mutation_and_publish_revision` method matches on `DbtModelMutation`, performs the specific model query (`INSERT`, `UPDATE`, or `DELETE`), and then runs the shared revision publication update.

### Decision 2: Application Service Simplification
- `DbtProjectApplicationService` handles the storage file copy-on-write orchestration and delegates the atomic database update to `apply_model_mutation_and_publish_revision`.
- Failed draft cleanup (`cleanup_failed_draft`) remains intact as compensation if either storage or database operations fail.

## Risks / Trade-offs

- [Risk] Regression in concurrent draft deletion or model update returns `None`.
  → *Mitigation*: The unified method preserves identical return semantics (`Option<DbtModel>` returning `None` if the model or project was deleted concurrently) and existing tests verify this behavior.

## Migration Plan

1. Define `DbtModelMutation` and revision domain helpers in `domain/dbt/`.
2. Add `apply_model_mutation_and_publish_revision` to `DbtProjectRepository` trait and Postgres implementation.
3. Update `DbtProjectApplicationService` methods to use the unified port.
4. Remove obsolete `create_and_publish_model`, `update_and_publish_model`, and `delete_and_publish_model` methods.
5. Run unit tests and boundary verifiers.
