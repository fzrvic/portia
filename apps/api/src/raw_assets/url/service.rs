use std::sync::Arc;
use uuid::Uuid;

use super::model::{
    NewUrlImport, UrlImportIdentity, UrlImportJob, UrlImportRequest, DEFAULT_MAX_BYTES,
};
use crate::raw_assets::repository::{CreateUrlJobError, UrlJobRepository};

#[derive(Debug, PartialEq, Eq)]
pub enum SubmitUrlImportError {
    Disabled,
    InvalidInput(String),
    WorkspaceNotFound,
    Persistence,
}

#[derive(Clone)]
pub struct UrlImportService {
    jobs: Arc<dyn UrlJobRepository>,
    enabled: bool,
    max_bytes: i64,
}

impl UrlImportService {
    pub fn new(jobs: Arc<dyn UrlJobRepository>, enabled: bool) -> Self {
        Self {
            jobs,
            enabled,
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }

    pub fn with_max_bytes(mut self, bytes: i64) -> Self {
        self.max_bytes = bytes;
        self
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub async fn submit(
        &self,
        workspace_id: Uuid,
        input: UrlImportRequest,
    ) -> Result<UrlImportJob, SubmitUrlImportError> {
        if !self.enabled {
            return Err(SubmitUrlImportError::Disabled);
        }
        let job = NewUrlImport::new(workspace_id, input, self.max_bytes)
            .map_err(SubmitUrlImportError::InvalidInput)?;
        self.jobs
            .create_with_dispatch(job)
            .await
            .map_err(|error| match error {
                CreateUrlJobError::WorkspaceNotFound => SubmitUrlImportError::WorkspaceNotFound,
                CreateUrlJobError::Persistence => SubmitUrlImportError::Persistence,
            })
    }

    pub async fn status(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<UrlImportJob>, String> {
        self.jobs
            .find_url_job(UrlImportIdentity {
                workspace_id,
                job_id,
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw_assets::repository::MockUrlJobRepository;

    fn request(url: &str) -> UrlImportRequest {
        UrlImportRequest {
            url: url.into(),
            name: None,
            description: None,
            file_name: None,
        }
    }

    #[tokio::test]
    async fn disabled_and_invalid_requests_do_not_persist_jobs() {
        let jobs = Arc::new(MockUrlJobRepository::new());
        let disabled = UrlImportService::new(jobs.clone(), false);
        assert_eq!(
            disabled
                .submit(Uuid::nil(), request("https://example.com/file.csv"))
                .await
                .unwrap_err(),
            SubmitUrlImportError::Disabled
        );
        let enabled = UrlImportService::new(jobs, true);
        assert!(matches!(
            enabled.submit(Uuid::nil(), request("bad")).await,
            Err(SubmitUrlImportError::InvalidInput(_))
        ));
    }
}
