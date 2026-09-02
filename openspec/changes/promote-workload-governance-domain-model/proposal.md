## Why

Currently, workload classification (`WorkloadClass`) is defined as a simple enum inside `apps/api/src/application/ports/workload_limiter.rs`, while priority weights, fairness ratios, and concurrency limits are hardcoded procedurally in `apps/api/src/application/workload_limiter.rs`.

Promoting workload governance models into a dedicated `apps/api/src/domain/workload/` module establishes a provider-neutral domain definition of computational workloads, priority classes, and execution budgets that protect interactive users from starvation caused by heavy background data operations.

## What Changes

- **Create `apps/api/src/domain/workload/` Module Hierarchy**:
  - `class.rs`: `WorkloadClass` enum (`InteractiveQuery`, `ExternalRawImport`, `LakeReconciliation`, `DbtTransformation`, `ControlPlane`) with priority weights.
  - `budget.rs`: `WorkloadBudget` value object encapsulating maximum concurrency quotas and burst allowances.
  - `mod.rs`: Re-export all workload domain types.
- **Refactor Application & Ports**:
  - Update `WorkloadLimiter` trait in `apps/api/src/application/ports/workload_limiter.rs` to reference the domain `WorkloadClass` and `WorkloadBudget`.
  - Update `apps/api/src/application/workload_limiter.rs` to utilize domain budget definitions.
- **Verification**:
  - Unit tests verifying priority ordering and budget calculations.
  - Run architecture boundary tests (`python3 apps/api/tests/verify_architecture_boundaries.py`).

## Capabilities

### New Capabilities
<!-- Internal domain model enhancement; no new external capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/domain/workload/`, `apps/api/src/application/ports/workload_limiter.rs`, `apps/api/src/application/workload_limiter.rs`.
- **APIs & MCP**: No changes to HTTP API endpoints, OpenAPI schemas, or MCP tool signatures.
- **Database**: No database migrations required.
