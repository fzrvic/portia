//! Query execution domain models, value objects, and aggregate roots.

pub mod aggregate;
pub mod purpose;
pub mod status;
pub mod task;

pub use aggregate::{validate_sql, CancellationOutcome, QueryExecution};
pub use purpose::QueryPurpose;
pub use status::ExecutionStatus;
pub use task::QueryExecutionTask;
