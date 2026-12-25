mod asset;
mod google_drive_job;
mod job;
mod pg_asset;
mod pg_google_drive_job;
mod pg_job;

#[cfg(test)]
pub use asset::MockRawRepository;

pub use asset::RawRepository;

pub use google_drive_job::GoogleDriveJobRepository;

#[cfg(test)]
pub use google_drive_job::MockGoogleDriveJobRepository;

#[cfg(test)]
pub use job::MockRawJobRepository;

pub use job::RawJobRepository;

pub use pg_asset::PostgresRawRepository;

pub use pg_google_drive_job::PostgresGoogleDriveJobRepository;

pub use pg_job::PostgresRawJobRepository;

mod pg_url_job;
mod url_job;

pub use pg_url_job::PostgresUrlJobRepository;
pub use url_job::{CreateUrlJobError, UrlAssetFiles, UrlImportAttempt, UrlImportExecutionRepository, UrlJobRepository};

#[cfg(test)]
pub use url_job::MockUrlJobRepository;
