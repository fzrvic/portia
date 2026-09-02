## 1. Domain Transformation Models

- [ ] 1.1 Create `apps/api/src/domain/dbt/project.rs` defining `DbtProject` aggregate root and `DbtProjectRevision`; verify with unit tests.
- [ ] 1.2 Create `apps/api/src/domain/dbt/materialization_run.rs` defining `DbtMaterializationRun` entity and status transitions; verify with unit tests.
- [ ] 1.3 Export models in `apps/api/src/domain/dbt/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::dbt::`.

## 2. Direct Domain Repository Ports and Application Migration

- [ ] 2.1 Update `apps/api/src/application/ports/dbt.rs` to use `DbtProject`, `DbtModel`, and `DbtMaterializationRun` directly in repository traits, eliminating intermediary `*Record` DTOs.
- [ ] 2.2 Update `apps/api/src/infrastructure/postgres/dbt_project.rs` and `dbt_materialization.rs` to map directly between PostgreSQL rows and domain entities.
- [ ] 2.3 Update `apps/api/src/application/dbt_materialization.rs` and routes to orchestrate directly with domain aggregates.

## 3. Architecture and Verification

- [ ] 3.1 Verify zero forbidden framework/persistence imports in `domain/dbt/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [ ] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets` and `python3 apps/api/tests/verify_dbt_api_contract.py`.
