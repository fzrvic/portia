//! Compatibility re-exports for environments during DDD migration.

pub use crate::application::ports::environment::{
    CreateEnvironmentInput, DataEnvironmentRecord, EnvironmentRepository,
};
pub use crate::infrastructure::postgres::environment::PostgresEnvironmentRepository;

pub type DataEnvironment = DataEnvironmentRecord;
