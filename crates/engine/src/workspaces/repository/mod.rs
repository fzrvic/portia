mod contract;
mod sqlite;
pub use contract::LocalWorkspaceRepository;
pub use sqlite::SqliteWorkspaceRepository;
pub const SCHEMA: &str = include_str!("schema.sql");
