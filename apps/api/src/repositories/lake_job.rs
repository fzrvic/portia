//! Compatibility re-exports for lake import jobs during DDD migration.

pub use crate::application::ports::lake::{LakeImportJobRecord, LakeJobRepository};
pub use crate::infrastructure::postgres::lake_job::PostgresLakeJobRepository;

pub type LakeImportJob = LakeImportJobRecord;
