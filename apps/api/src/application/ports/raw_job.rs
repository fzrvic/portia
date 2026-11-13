//! Raw Kaggle dataset import job application port (re-export).

pub use crate::domain::jobs::ImportProgress;
pub use crate::modules::raw_assets::model::KaggleImportJob;
#[cfg(test)]
pub use crate::modules::raw_assets::repository::{MockKaggleImporter, MockRawJobRepository};
pub use crate::modules::raw_assets::repository::{KaggleImporter, RawJobRepository};

// Transitional type aliases for backwards compatibility
pub type DatasetImportJobRecord = KaggleImportJob;
pub type KaggleImportJobRecord = KaggleImportJob;
