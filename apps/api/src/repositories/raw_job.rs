//! Compatibility re-exports for raw jobs during DDD migration.

pub use crate::application::ports::raw_job::{DatasetImportJobRecord, RawJobRepository};
pub use crate::infrastructure::postgres::raw_job::PostgresRawJobRepository;

pub type DatasetImportJob = DatasetImportJobRecord;
