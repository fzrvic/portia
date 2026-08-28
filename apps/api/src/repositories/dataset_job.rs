//! Compatibility re-exports for dataset reconciliation jobs during DDD migration.

pub use crate::application::ports::dataset::{
    DatasetJobRepository, DatasetReconciliationJobRecord,
};
pub use crate::infrastructure::postgres::dataset_job::PostgresDatasetJobRepository;

pub type DatasetReconciliationJob = DatasetReconciliationJobRecord;
