//! Compatibility re-exports for datasets during DDD migration.

pub use crate::application::ports::dataset::{DatasetRecord, DatasetRepository};
pub use crate::infrastructure::postgres::dataset::PostgresDatasetRepository;

pub type Dataset = DatasetRecord;
