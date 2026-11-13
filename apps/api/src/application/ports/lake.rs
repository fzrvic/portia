//! Lake persistence and jobs application port (re-export).

pub use crate::modules::lake::model::LakeImportJob;
#[cfg(test)]
pub use crate::modules::lake::repository::{
    MockLakeCatalogManager, MockLakeJobRepository, MockLakeRepository,
};
pub use crate::modules::lake::repository::{
    LakeCatalogManager, LakeJobRepository, LakePromotionReceipt, LakeRepository,
    LakeWorkflowLauncher,
};

// Transitional type alias for backwards compatibility
pub type LakeImportJobRecord = LakeImportJob;
