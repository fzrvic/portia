mod error;
mod materialization;
mod pg_error;
mod pg_materialization;
mod pg_project;
mod project;
pub mod runner;
pub mod store;

pub use error::DbtRepositoryError;
pub use materialization::DbtMaterializationRepository;
pub use pg_materialization::PostgresDbtMaterializationRepository;
pub use pg_project::PostgresDbtProjectRepository;
pub use project::DbtProjectRepository;
pub use runner::{DbtRunRequest, DbtRunResult};
pub use store::{
    configured_store, project_prefix, revision_prefix, DbtProjectStore, LocalDbtProjectStore,
    S3DbtProjectStore,
};

#[cfg(test)]
pub use materialization::MockDbtMaterializationRepository;
#[cfg(test)]
pub use project::MockDbtProjectRepository;
#[cfg(test)]
pub use store::MockDbtProjectStore;
