//! Application-owned records and repository contracts for the dbt bounded
//! context.
//!
//! SQLx error and row-mapping coupling is retained temporarily and removed in
//! the semantic DDD cleanup stage.

mod error;
mod materialization;
mod project;

pub use error::DbtRepositoryError;
pub use materialization::{DbtMaterializationRepository, DbtMaterializationRun};
pub use project::{DbtModel, DbtProject, DbtProjectRepository, DbtProjectRevision};

#[cfg(test)]
pub use materialization::MockDbtMaterializationRepository;
#[cfg(test)]
pub use project::MockDbtProjectRepository;
