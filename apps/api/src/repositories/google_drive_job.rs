//! Compatibility re-exports for Google Drive jobs during DDD migration.

pub use crate::application::ports::google_drive_job::{
    GoogleDriveImportJobRecord, GoogleDriveJobRepository,
};
pub use crate::infrastructure::postgres::google_drive_job::PostgresGoogleDriveJobRepository;

pub type GoogleDriveImportJob = GoogleDriveImportJobRecord;
