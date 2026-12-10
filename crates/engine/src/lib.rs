//! Embedded engine primitives shared by hosted and desktop delivery adapters.
//! Paths, connections, cancellation and orchestration are supplied by callers.
pub mod dbt;
pub mod job_status;
pub mod local_runtime;
pub mod query_execution;
pub mod raw_assets;
pub mod schema;
pub mod sql_engine;
pub mod sqlite_import;
pub mod workspaces;

pub mod datasets;
pub mod lake;
