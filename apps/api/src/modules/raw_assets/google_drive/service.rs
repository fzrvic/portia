use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use uuid::Uuid;

use crate::modules::raw_assets::{GoogleDriveImportJob, RawRepository};
use crate::shared::temporal::WorkflowDispatchOutboxRepository;


pub use super::client::*;
#[derive(Clone)]
pub struct GoogleDriveImportManager {
    jobs: Arc<dyn crate::modules::raw_assets::GoogleDriveJobRepository>,
    raw_repo: Arc<dyn RawRepository>,
    client: Option<Arc<dyn GoogleDriveSubmissionClient>>,
    max_bytes: u64,
    workflow_outbox: Option<std::sync::Arc<dyn WorkflowDispatchOutboxRepository>>,
}

impl GoogleDriveImportManager {
    pub fn new(
        jobs: Arc<dyn crate::modules::raw_assets::GoogleDriveJobRepository>,
        raw_repo: Arc<dyn RawRepository>,
    ) -> Self {
        Self {
            jobs,
            raw_repo,
            client: GoogleDriveClient::from_env()
                .map(|c| Arc::new(c) as Arc<dyn GoogleDriveSubmissionClient>),
            max_bytes: configured_max_bytes(),
            workflow_outbox: None,
        }
    }

    pub fn with_client(mut self, client: Option<Arc<dyn GoogleDriveSubmissionClient>>) -> Self {
        self.client = client;
        self
    }
    pub fn with_workflow_outbox(
        mut self,
        outbox: std::sync::Arc<dyn WorkflowDispatchOutboxRepository>,
    ) -> Self {
        self.workflow_outbox = Some(outbox);
        self
    }

    pub fn configured(&self) -> bool {
        self.client.is_some()
    }

    pub async fn submit(
        &self,
        workspace_id: Uuid,
        file_id: String,
        display_name: String,
        description: Option<String>,
    ) -> Result<GoogleDriveImportJob, String> {
        let client = self.client()?;
        // Fetch metadata to verify access and get file details
        let metadata = client.get_metadata(&file_id).await?;
        let size_bytes = metadata
            .size
            .as_ref()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        let source_key = source_key(&file_id);
        self.ensure_source_not_imported(workspace_id, &source_key)
            .await?;

        let source_metadata = json!({
            "provider": "google_drive",
            "source_key": source_key,
            "file_id": file_id,
            "original_name": metadata.name,
            "size_bytes": size_bytes,
            "mime_type": metadata.mime_type,
            "imported_at": Utc::now(),
        });

        let job_repo = &self.jobs;

        let job = job_repo
            .create_google_drive_import_job(
                Uuid::new_v4(),
                workspace_id,
                &file_id,
                &metadata.name,
                &display_name,
                description.as_deref(),
                source_metadata,
                self.max_bytes as i64,
            )
            .await
            .map_err(|error| error.to_string())?;

        if let Some(outbox) = &self.workflow_outbox {
            let command = crate::shared::temporal::commands::GoogleDriveRawImportCommand::new(
                job.id,
                workspace_id,
                &job.file_id,
                &job.file_name,
                &job.display_name,
                job.description.clone(),
                job.source_metadata.clone(),
                job.max_bytes as u64,
            )?;
            let workflow_id =
                crate::shared::temporal::task_identity::DurableTaskKind::GoogleDriveRawImport
                    .format_workflow_id(job.id);
            let dispatch_envelope =
                crate::shared::temporal::task_dispatch::WorkflowDispatchEnvelope::from_command(
                    crate::shared::temporal::task_identity::DurableTaskKind::GoogleDriveRawImport,
                    job.id,
                    workspace_id,
                    workflow_id,
                    &command,
                )?;
            if let Err(error) = outbox.enqueue(&dispatch_envelope).await {
                let _ = job_repo.fail_google_drive_import_job(job.id, &error).await;
                return Err(error);
            }
        }

        Ok(job)
    }

    pub async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJob>, String> {
        let job_repo = &self.jobs;

        job_repo
            .get_google_drive_import_job(workspace_id, job_id)
            .await
    }

    pub async fn fail(&self, job_id: Uuid, error: &str) -> Result<(), String> {
        let job_repo = &self.jobs;

        job_repo.fail_google_drive_import_job(job_id, error).await
    }

    async fn ensure_source_not_imported(
        &self,
        workspace_id: Uuid,
        source_key: &str,
    ) -> Result<(), String> {
        if self
            .raw_repo
            .has_source_key(workspace_id, source_key)
            .await?
        {
            return Err("This Google Drive file is already in the repository".to_string());
        }
        Ok(())
    }

    fn client(&self) -> Result<&dyn GoogleDriveSubmissionClient, String> {
        self.client.as_deref().ok_or_else(|| {
            "Google Drive import is not configured. Set GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, and GOOGLE_REFRESH_TOKEN on the API container."
                .to_string()
        })
    }
}

#[cfg(test)]

mod tests {
    use super::{validate_file_id, GoogleDriveImportManager};
    use crate::modules::raw_assets::repository::MockRawRepository;
    use sqlx::postgres::PgPoolOptions;
    use std::sync::Arc;
    use uuid::Uuid;

    fn manager(raw_repo: MockRawRepository) -> GoogleDriveImportManager {
        GoogleDriveImportManager::new(
            Arc::new(
                crate::modules::raw_assets::PostgresGoogleDriveJobRepository::new(
                    PgPoolOptions::new()
                        .connect_lazy(
                            "postgres://learnsql:learnsql_password@localhost:5432/learnsql_db",
                        )
                        .unwrap(),
                ),
            ),
            Arc::new(raw_repo),
        )
    }

    #[tokio::test]
    async fn rejects_an_existing_google_drive_source_key() {
        let workspace_id = Uuid::new_v4();
        let mut raw_repo = MockRawRepository::new();
        raw_repo
            .expect_has_source_key()
            .with(
                mockall::predicate::eq(workspace_id),
                mockall::predicate::eq("google_drive:drive-file"),
            )
            .returning(|_, _| Box::pin(async { Ok(true) }));

        let error = manager(raw_repo)
            .ensure_source_not_imported(workspace_id, "google_drive:drive-file")
            .await
            .unwrap_err();

        assert_eq!(error, "This Google Drive file is already in the repository");
    }

    #[tokio::test]
    async fn propagates_google_drive_source_key_lookup_failure() {
        let mut raw_repo = MockRawRepository::new();
        raw_repo
            .expect_has_source_key()
            .returning(|_, _| Box::pin(async { Err("raw lookup failed".to_string()) }));

        let error = manager(raw_repo)
            .ensure_source_not_imported(Uuid::new_v4(), "google_drive:drive-file")
            .await
            .unwrap_err();

        assert_eq!(error, "raw lookup failed");
    }

    #[test]
    fn validates_google_drive_file_id() {
        assert!(validate_file_id("1a2b3c4d5e6f7g8h9i0j_KLMNOPQRST_uvwxyz-abc").is_ok());
        assert!(validate_file_id("").is_err());
        assert!(validate_file_id("short").is_err());
        assert!(validate_file_id("invalid/char/here").is_err());
    }
}
