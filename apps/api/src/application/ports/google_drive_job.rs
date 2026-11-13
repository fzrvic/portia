//! Google Drive import job application port (re-export).

pub use crate::domain::jobs::ImportProgress;
pub use crate::modules::raw_assets::model::GoogleDriveImportJob;
#[cfg(test)]
pub use crate::modules::raw_assets::repository::{
    MockGoogleDriveImporter, MockGoogleDriveJobRepository,
};
pub use crate::modules::raw_assets::repository::{
    GoogleDriveImporter, GoogleDriveJobRepository,
};

// Transitional type alias for backwards compatibility
pub type GoogleDriveImportJobRecord = GoogleDriveImportJob;
