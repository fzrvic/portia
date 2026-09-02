//! Workload budget value object encapsulating concurrency and rate allocations.

use serde::{Deserialize, Serialize};
use super::class::WorkloadClass;

/// Value object representing the allocated execution capacity and prioritization for a workload class.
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
