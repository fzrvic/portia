//! Application-owned repository contracts for the dbt bounded context.

mod error;
mod materialization;
mod project;

pub use crate::domain::dbt::{DbtMaterializationRun, DbtModel, DbtProject, DbtProjectRevision};
pub use error::DbtRepositoryError;
pub use materialization::DbtMaterializationRepository;
pub use project::DbtProjectRepository;

#[cfg(test)]
pub use materialization::MockDbtMaterializationRepository;
#[cfg(test)]
pub use project::MockDbtProjectRepository;
