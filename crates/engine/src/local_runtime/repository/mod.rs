mod contract;
mod sqlite;
pub use contract::TaskRepository;
pub use sqlite::SqliteTaskRepository;
pub const SCHEMA: &str = include_str!("schema.sql");
