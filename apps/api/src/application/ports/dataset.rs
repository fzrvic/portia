//! Dataset persistence and reconciliation jobs application port (re-export).

pub use crate::modules::datasets::model::{Dataset, DatasetReconciliationJob};
#[cfg(test)]
pub use crate::modules::datasets::repository::{
    MockDatasetJobRepository, MockDatasetRepository,
};
pub use crate::modules::datasets::repository::{
    DatasetJobRepository, DatasetRepository, DatasetWorkflowLauncher,
};

// Transitional type alias for backwards compatibility
pub type DatasetReconciliationJobRecord = DatasetReconciliationJob;
