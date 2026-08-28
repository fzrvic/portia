//! Compatibility re-exports for lake change outbox during DDD migration.

pub use crate::application::ports::lake_change_outbox::{
    LakeChangeOutboxEvent, LakeChangeOutboxRepository,
};
pub use crate::infrastructure::postgres::lake_change_outbox::PostgresLakeChangeOutboxRepository;
