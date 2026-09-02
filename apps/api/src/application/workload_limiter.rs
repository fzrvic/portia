use std::sync::Arc;

use crate::application::ports::workload_limiter::{WorkloadClass, WorkloadLimiter, WorkloadPermit};

#[derive(Clone)]
pub struct LimitedWorkloadService {
    limiter: Arc<dyn WorkloadLimiter>,
    workload: WorkloadClass,
}

impl LimitedWorkloadService {
    pub fn new(limiter: Arc<dyn WorkloadLimiter>, workload: WorkloadClass) -> Self {
        Self { limiter, workload }
    }

    pub async fn acquire(&self) -> Result<Box<dyn WorkloadPermit>, String> {
        self.limiter.acquire(self.workload).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use crate::application::ports::workload_limiter::{
        WorkloadClass, WorkloadLimiter, WorkloadPermit,
    };

    use super::LimitedWorkloadService;

    struct Permit;
    impl WorkloadPermit for Permit {}

    #[derive(Default)]
    struct FakeLimiter(Mutex<Vec<WorkloadClass>>);

    #[async_trait::async_trait]
    impl WorkloadLimiter for FakeLimiter {
        async fn acquire(
            &self,
            workload: WorkloadClass,
        ) -> Result<Box<dyn WorkloadPermit>, String> {
            self.0.lock().unwrap().push(workload);
            Ok(Box::new(Permit))
        }
    }

    #[tokio::test]
    async fn forwards_each_workload_class_to_the_shared_limiter() {
        let limiter = Arc::new(FakeLimiter::default());
        for workload in [
            WorkloadClass::ExternalRawImport,
            WorkloadClass::Repository,
            WorkloadClass::Query,
        ] {
            LimitedWorkloadService::new(limiter.clone(), workload)
                .acquire()
                .await
                .unwrap();
        }
        assert_eq!(
            *limiter.0.lock().unwrap(),
            vec![
                WorkloadClass::ExternalRawImport,
                WorkloadClass::Repository,
                WorkloadClass::Query,
            ]
        );
    }
}
