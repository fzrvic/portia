//! Raw assets application port (re-export).

pub use crate::modules::raw_assets::model::{
    KaggleRemoteFile, KaggleSearchResult, RawAsset, RawFile,
};
#[cfg(test)]
pub use crate::modules::raw_assets::repository::{MockRawRepository, MockRawStorageManager};
pub use crate::modules::raw_assets::repository::{RawRepository, RawStorageManager};

// Transitional type aliases for backwards compatibility
pub type KaggleFileRecord = KaggleRemoteFile;
pub type KaggleSearchResultRecord = KaggleSearchResult;
