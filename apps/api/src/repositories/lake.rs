//! Compatibility re-exports for lake persistence during DDD migration.

pub use crate::application::ports::lake::{LakeRepository, LakeTableOriginRecord, LakeTableRecord};
pub use crate::infrastructure::postgres::lake::PostgresLakeRepository;

pub type LakeTable = LakeTableRecord;
pub type LakeTableOrigin = LakeTableOriginRecord;
