//! Workload classification, priority budgets, capacity leases, and Tokio semaphore limiter.

use std::{fmt, str::FromStr, sync::Arc};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkloadClass {
    ExternalRawImport,
    Repository,
    Query,
    LakeReconciliation,
    DbtTransformation,
    ControlPlane,
    InteractiveQuery,
}

impl WorkloadClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ExternalRawImport => "external_raw_import",
            Self::Repository => "repository",
            Self::Query => "query",
            Self::LakeReconciliation => "lake_reconciliation",
            Self::DbtTransformation => "dbt_transformation",
            Self::ControlPlane => "control_plane",
            Self::InteractiveQuery => "interactive_query",
        }
    }

    pub fn priority_weight(&self) -> u32 {
        match self {
            Self::ControlPlane => 200,
            Self::Query | Self::InteractiveQuery => 100,
            Self::Repository | Self::LakeReconciliation => 50,
            Self::DbtTransformation => 40,
            Self::ExternalRawImport => 30,
        }
    }

    pub fn default_concurrency_limit(&self) -> usize {
        match self {
            Self::ControlPlane => 4,
            Self::Query | Self::InteractiveQuery => 2,
            Self::Repository | Self::LakeReconciliation => 1,
            Self::DbtTransformation => 1,
            Self::ExternalRawImport => 1,
        }
    }
}

impl fmt::Display for WorkloadClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for WorkloadClass {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "external_raw_import" | "raw_import" | "import" => Ok(Self::ExternalRawImport),
            "repository" | "repo" => Ok(Self::Repository),
            "query" => Ok(Self::Query),
            "lake_reconciliation" | "reconciliation" => Ok(Self::LakeReconciliation),
            "dbt_transformation" | "dbt" => Ok(Self::DbtTransformation),
            "control_plane" | "control" => Ok(Self::ControlPlane),
            "interactive_query" | "interactive" => Ok(Self::InteractiveQuery),
            other => Err(format!("Unknown workload class: '{other}'")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkloadBudget {
    pub class: WorkloadClass,
    pub max_concurrency: usize,
    pub priority_weight: u32,
}

impl WorkloadBudget {
    pub fn new(class: WorkloadClass, max_concurrency: usize, priority_weight: u32) -> Result<Self, String> {
        if max_concurrency == 0 {
            return Err("Max concurrency must be greater than zero".to_string());
        }
        if priority_weight == 0 {
            return Err("Priority weight must be greater than zero".to_string());
        }
        Ok(Self {
            class,
            max_concurrency,
            priority_weight,
        })
    }

    pub fn default_for(class: WorkloadClass) -> Self {
        Self {
            class,
            max_concurrency: class.default_concurrency_limit(),
            priority_weight: class.priority_weight(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkloadLease {
    pub id: Uuid,
    pub class: WorkloadClass,
    pub acquired_at: DateTime<Utc>,
}

impl WorkloadLease {
    pub fn new(id: Uuid, class: WorkloadClass, acquired_at: DateTime<Utc>) -> Result<Self, String> {
        if id.is_nil() {
            return Err("Lease ID cannot be nil".to_string());
        }
        Ok(Self {
            id,
            class,
            acquired_at,
        })
    }

    pub fn issue(class: WorkloadClass) -> Self {
        Self {
            id: Uuid::new_v4(),
            class,
            acquired_at: Utc::now(),
        }
    }
}

pub trait WorkloadPermit: Send {}

#[async_trait::async_trait]
pub trait WorkloadLimiter: Send + Sync {
    async fn acquire(&self, workload: WorkloadClass) -> Result<Box<dyn WorkloadPermit>, String>;
}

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
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;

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

    #[test]
    fn test_workload_class_properties_and_parsing() {
        assert_eq!(WorkloadClass::Query.as_str(), "query");
        assert_eq!(WorkloadClass::Query.to_string(), "query");
        assert!(WorkloadClass::Query.priority_weight() > WorkloadClass::ExternalRawImport.priority_weight());
        assert!(WorkloadClass::ControlPlane.priority_weight() > WorkloadClass::Query.priority_weight());

        assert_eq!(WorkloadClass::Query.default_concurrency_limit(), 2);
        assert_eq!(WorkloadClass::Repository.default_concurrency_limit(), 1);

        assert_eq!("query".parse::<WorkloadClass>().unwrap(), WorkloadClass::Query);
        assert_eq!("external_raw_import".parse::<WorkloadClass>().unwrap(), WorkloadClass::ExternalRawImport);
        assert_eq!("repository".parse::<WorkloadClass>().unwrap(), WorkloadClass::Repository);
        assert_eq!("dbt".parse::<WorkloadClass>().unwrap(), WorkloadClass::DbtTransformation);
        assert!("unknown".parse::<WorkloadClass>().is_err());
    }

    #[test]
    fn test_workload_budget_creation_and_defaults() {
        let budget = WorkloadBudget::default_for(WorkloadClass::Query);
        assert_eq!(budget.class, WorkloadClass::Query);
        assert_eq!(budget.max_concurrency, 2);
        assert_eq!(budget.priority_weight, 100);

        assert!(WorkloadBudget::new(WorkloadClass::Repository, 1, 50).is_ok());
        assert!(WorkloadBudget::new(WorkloadClass::Repository, 0, 50).is_err());
        assert!(WorkloadBudget::new(WorkloadClass::Repository, 1, 0).is_err());
    }

    #[test]
    fn test_workload_lease_creation() {
        let lease = WorkloadLease::issue(WorkloadClass::Query);
        assert!(!lease.id.is_nil());
        assert_eq!(lease.class, WorkloadClass::Query);

        assert!(WorkloadLease::new(Uuid::nil(), WorkloadClass::Repository, Utc::now()).is_err());
        assert!(WorkloadLease::new(Uuid::new_v4(), WorkloadClass::Repository, Utc::now()).is_ok());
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
