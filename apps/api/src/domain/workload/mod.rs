//! Domain models for workload classification, priority budgets, and capacity leases.

pub mod budget;
pub mod class;
pub mod lease;

pub use budget::WorkloadBudget;
pub use class::WorkloadClass;
pub use lease::WorkloadLease;
