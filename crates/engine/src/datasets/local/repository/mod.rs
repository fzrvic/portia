mod contract;
mod sqlite;
pub use contract::LocalDatasetRepository;
pub use sqlite::SqliteDatasetRepository;
pub const SCHEMA: &str = include_str!("schema.sql");
