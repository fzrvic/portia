//! Application-owned repository contracts for dbt (re-export).

pub use crate::modules::dbt::model::{
    DbtMaterializationRun, DbtModel, DbtProject, DbtProjectRevision,
};
pub use crate::modules::dbt::repository::{
    DbtMaterializationRepository, DbtProjectRepository, DbtRepositoryError,
};

#[cfg(test)]
pub use crate::modules::dbt::repository::{
    MockDbtMaterializationRepository, MockDbtProjectRepository,
};
