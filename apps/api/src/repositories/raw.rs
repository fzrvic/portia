//! Compatibility re-exports for raw assets during DDD migration.

pub use crate::application::ports::raw::{RawAssetRecord, RawFileRecord, RawRepository};
pub use crate::infrastructure::postgres::raw::PostgresRawRepository;

pub type RawAsset = RawAssetRecord;
pub type RawFile = RawFileRecord;
