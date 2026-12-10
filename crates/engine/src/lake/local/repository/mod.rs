mod contract;
mod sqlite;
pub use contract::CatalogRepository;
pub use sqlite::SqliteCatalogRepository;
pub const SCHEMA: &str = include_str!("schema.sql");
