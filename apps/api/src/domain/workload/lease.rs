//! Workload lease domain entity representing active capacity reservation.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::class::WorkloadClass;

/// Domain model representing an actively leased execution slot for a specific workload class.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workload_lease_creation() {
        let lease = WorkloadLease::issue(WorkloadClass::Query);
        assert!(!lease.id.is_nil());
        assert_eq!(lease.class, WorkloadClass::Query);

        assert!(WorkloadLease::new(Uuid::nil(), WorkloadClass::Repository, Utc::now()).is_err());
        assert!(WorkloadLease::new(Uuid::new_v4(), WorkloadClass::Repository, Utc::now()).is_ok());
    }
}
