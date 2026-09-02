//! Environment domain models, value objects, and aggregate roots.

pub mod aggregate;
pub mod provider;
pub mod schema;

pub use aggregate::DataEnvironment;
pub use provider::{validate_environment_name, ProviderType};
pub use schema::{ColumnSchema, TableSchema};
