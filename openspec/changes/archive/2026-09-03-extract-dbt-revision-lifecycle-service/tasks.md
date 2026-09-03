## 1. Domain DBT Mutation Models

- [x] 1.1 Create `DbtModelMutation` enum and `DbtProjectRevision` lifecycle methods in `apps/api/src/domain/dbt/` with unit tests.
- [x] 1.2 Re-export `DbtModelMutation` in `apps/api/src/domain/dbt/mod.rs` and `apps/api/src/domain/dbt.rs`.

## 2. Port and Repository Unification

- [x] 2.1 Add `apply_model_mutation_and_publish_revision` to `DbtProjectRepository` trait in `apps/api/src/application/ports/dbt/project.rs`.
- [x] 2.2 Implement `apply_model_mutation_and_publish_revision` in `apps/api/src/infrastructure/postgres/dbt_project.rs` and remove obsolete composite methods.
- [x] 2.3 Refactor `DbtProjectApplicationService` in `apps/api/src/application/dbt.rs` (`create_model`, `update_model`, `delete_model`) to use `apply_model_mutation_and_publish_revision` and add unit tests.

## 3. Verification

- [x] 3.1 Verify architecture boundaries with `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
