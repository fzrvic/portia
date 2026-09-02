## 1. Domain Workload Models

- [x] 1.1 Create `apps/api/src/domain/workload/class.rs` defining `WorkloadClass` enum; verify with unit tests.
- [x] 1.2 Create `apps/api/src/domain/workload/budget.rs` and `lease.rs` defining `WorkloadBudget` and `WorkloadLease`; verify with unit tests.
- [x] 1.3 Export models in `apps/api/src/domain/workload/mod.rs` and update `apps/api/src/domain/mod.rs`; verify `cargo test --manifest-path apps/api/Cargo.toml --lib domain::workload::`.

## 2. Direct Domain Ports and Application Migration

- [x] 2.1 Update `apps/api/src/application/ports/workload_limiter.rs` to use `WorkloadClass` and `WorkloadLease` directly in `WorkloadLimiter` trait methods.
- [x] 2.2 Update `apps/api/src/infrastructure/workload_limiter.rs` and services to orchestrate with domain workload models.

## 3. Architecture and Verification

- [x] 3.1 Verify zero forbidden framework/concurrency imports in `domain/workload/` using `python3 apps/api/tests/verify_architecture_boundaries.py`.
- [x] 3.2 Run full test suite: `cargo test --manifest-path apps/api/Cargo.toml --all-targets`.
