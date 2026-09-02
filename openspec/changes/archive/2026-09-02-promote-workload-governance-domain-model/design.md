## Context

See `proposal.md - Why`. Currently, workload classes and concurrency rules are mixed between `application/ports/workload_limiter.rs` and `application/workload_limiter.rs`.

The domain layer must own provider-neutral capacity budgets, admission policies, and lease invariants, free from Tokio semaphores, mutexes, and channel primitives. Repository and service traits in `application/ports/` must directly accept and return domain types (`WorkloadClass`, `WorkloadBudget`, `WorkloadLease`).

## Goals / Non-Goals

**Goals:**
- Implement `WorkloadClass`, `WorkloadBudget`, and `WorkloadLease` in `domain/workload/`.
- Encapsulate priority hierarchy and default concurrency allowances in domain rules.
- Direct Domain Ports: `WorkloadLimiter` trait in `application/ports/` directly operates on domain `WorkloadClass` and `WorkloadLease` without anemic DTO wrappers.
- Keep the domain free from Tokio semaphores, mutexes, and channel primitives.

**Non-Goals:**
- Changing runtime semaphore mechanics in `application/workload_limiter.rs`.

## Decisions

### Decision 1: Domain-Owned `WorkloadClass` & `WorkloadBudget`

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkloadClass {
    InteractiveQuery,
    ExternalRawImport,
    LakeReconciliation,
    DbtTransformation,
    ControlPlane,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkloadBudget {
    pub max_concurrency: usize,
    pub priority_weight: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkloadLease {
    pub id: Uuid,
    pub class: WorkloadClass,
    pub acquired_at: chrono::DateTime<chrono::Utc>,
}
```

*Rationale*: Keeps computational governance concepts testable in isolation from concurrency primitives.

### Decision 2: Direct Domain Port for WorkloadLimiter

```rust
#[async_trait::async_trait]
pub trait WorkloadLimiter: Send + Sync {
    async fn acquire(&self, workspace_id: Uuid, class: WorkloadClass) -> Result<WorkloadLease, String>;
    async fn release(&self, lease: WorkloadLease) -> Result<(), String>;
}
```

*Rationale*: Direct domain types avoid ceremonial record wrapping at port boundaries.

## Risks / Trade-offs

- **[Risk]** Updating references across application services.  
  *Mitigation*: Provide transitional re-exports in `application::ports::workload_limiter`.
