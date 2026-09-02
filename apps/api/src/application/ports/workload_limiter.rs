//! Application boundary for worker capacity policies.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkloadClass {
    ExternalRawImport,
    Repository,
    Query,
}

pub trait WorkloadPermit: Send {}

#[async_trait::async_trait]
pub trait WorkloadLimiter: Send + Sync {
    async fn acquire(&self, workload: WorkloadClass) -> Result<Box<dyn WorkloadPermit>, String>;
}
