use std::sync::Arc;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::application::ports::workload_limiter::{WorkloadClass, WorkloadLimiter, WorkloadPermit};

pub struct TokioWorkloadPermit(#[allow(dead_code)] OwnedSemaphorePermit);

impl WorkloadPermit for TokioWorkloadPermit {}

#[derive(Clone)]
pub struct TokioWorkloadLimiter {
    external_raw_imports: Arc<Semaphore>,
    repository: Arc<Semaphore>,
    query: Arc<Semaphore>,
}

impl TokioWorkloadLimiter {
    pub fn with_current_limits() -> Self {
        Self {
            external_raw_imports: Arc::new(Semaphore::new(
                WorkloadClass::ExternalRawImport.default_concurrency_limit(),
            )),
            repository: Arc::new(Semaphore::new(
                WorkloadClass::Repository.default_concurrency_limit(),
            )),
            query: Arc::new(Semaphore::new(
                WorkloadClass::Query.default_concurrency_limit(),
            )),
        }
    }

    fn semaphore(&self, workload: WorkloadClass) -> Arc<Semaphore> {
        match workload {
            WorkloadClass::ExternalRawImport => self.external_raw_imports.clone(),
            WorkloadClass::Repository | WorkloadClass::LakeReconciliation | WorkloadClass::DbtTransformation => {
                self.repository.clone()
            }
            WorkloadClass::Query | WorkloadClass::InteractiveQuery | WorkloadClass::ControlPlane => {
                self.query.clone()
            }
        }
    }
}

#[async_trait::async_trait]
impl WorkloadLimiter for TokioWorkloadLimiter {
    async fn acquire(&self, workload: WorkloadClass) -> Result<Box<dyn WorkloadPermit>, String> {
        let permit = self
            .semaphore(workload)
            .acquire_owned()
            .await
            .map_err(|error| error.to_string())?;
        Ok(Box::new(TokioWorkloadPermit(permit)))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::application::ports::workload_limiter::{WorkloadClass, WorkloadLimiter};

    use super::TokioWorkloadLimiter;

    #[tokio::test]
    async fn current_limits_preserve_workload_capacity() {
        let limiter = TokioWorkloadLimiter::with_current_limits();
        let external = limiter
            .acquire(WorkloadClass::ExternalRawImport)
            .await
            .unwrap();
        assert!(tokio::time::timeout(
            Duration::from_millis(5),
            limiter.acquire(WorkloadClass::ExternalRawImport)
        )
        .await
        .is_err());
        drop(external);

        let repository = limiter.acquire(WorkloadClass::Repository).await.unwrap();
        assert!(tokio::time::timeout(
            Duration::from_millis(5),
            limiter.acquire(WorkloadClass::Repository)
        )
        .await
        .is_err());
        drop(repository);

        let first_query = limiter.acquire(WorkloadClass::Query).await.unwrap();
        let second_query = limiter.acquire(WorkloadClass::Query).await.unwrap();
        assert!(tokio::time::timeout(
            Duration::from_millis(5),
            limiter.acquire(WorkloadClass::Query)
        )
        .await
        .is_err());
        drop((first_query, second_query));
    }
}
