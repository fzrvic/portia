//! Application boundary for worker capacity policies and execution permits.

pub use crate::domain::workload::{WorkloadBudget, WorkloadClass, WorkloadLease};

pub trait WorkloadPermit: Send {}

#[async_trait::async_trait]
pub trait WorkloadLimiter: Send + Sync {
    async fn acquire(&self, workload: WorkloadClass) -> Result<Box<dyn WorkloadPermit>, String>;
}
