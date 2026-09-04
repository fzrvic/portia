use std::{
    env,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

use chrono::Utc;
use futures_util::StreamExt;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::application::ports::google_drive_job::GoogleDriveImportJobRecord as GoogleDriveImportJob;
use crate::application::ports::import_progress::ImportProgress;
use crate::application::ports::raw::RawRepository;

const DEFAULT_MAX_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB

#[derive(Clone)]
pub struct GoogleDriveImportManager {
    pool: PgPool,
    raw_repo: Arc<dyn RawRepository>,
    client: Option<GoogleDriveClient>,
    max_bytes: u64,
    workflow_outbox: Option<
        std::sync::Arc<
            dyn crate::application::ports::task_dispatch::WorkflowDispatchOutboxRepository,
        >,
    >,
}

#[derive(Clone)]
pub struct GoogleDriveClient {
    http: Client,
    client_id: String,
    client_secret: String,
    refresh_token: String,
}

#[derive(Deserialize, Debug, Clone)]
struct TokenResponse {
    access_token: String,
}

#[derive(Deserialize, Debug, Clone)]
struct GoogleDriveFileMetadata {
    name: String,
    #[serde(default)]
    size: Option<String>,
    #[serde(rename = "mimeType")]
    mime_type: Option<String>,
}

impl GoogleDriveImportManager {
    pub fn new(pool: PgPool, raw_repo: Arc<dyn RawRepository>) -> Self {
        Self {
            pool,
            raw_repo,
            client: GoogleDriveClient::from_env(),
            max_bytes: configured_max_bytes(),
            workflow_outbox: None,
        }
    }

    pub fn with_workflow_outbox(
        mut self,
        outbox: std::sync::Arc<
            dyn crate::application::ports::task_dispatch::WorkflowDispatchOutboxRepository,
        >,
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

        let job_repo = crate::infrastructure::postgres::PostgresGoogleDriveJobRepository::new(
            self.pool.clone(),
        );
        use crate::application::ports::google_drive_job::GoogleDriveJobRepository;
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
            let command = crate::domain::tasks::GoogleDriveRawImportCommand::new(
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
                crate::application::durable_tasks::DurableTaskKind::GoogleDriveRawImport
                    .format_workflow_id(job.id);
            let dispatch_envelope =
                crate::application::ports::task_dispatch::WorkflowDispatchEnvelope::from_command(
                    crate::application::durable_tasks::DurableTaskKind::GoogleDriveRawImport,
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
        let job_repo = crate::infrastructure::postgres::PostgresGoogleDriveJobRepository::new(
            self.pool.clone(),
        );
        use crate::application::ports::google_drive_job::GoogleDriveJobRepository;
        job_repo
            .get_google_drive_import_job(workspace_id, job_id)
            .await
    }

    pub async fn fail(&self, job_id: Uuid, error: &str) -> Result<(), String> {
        let job_repo = crate::infrastructure::postgres::PostgresGoogleDriveJobRepository::new(
            self.pool.clone(),
        );
        use crate::application::ports::google_drive_job::GoogleDriveJobRepository;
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

    fn client(&self) -> Result<&GoogleDriveClient, String> {
        self.client.as_ref().ok_or_else(|| {
            "Google Drive import is not configured. Set GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, and GOOGLE_REFRESH_TOKEN on the API container."
                .to_string()
        })
    }
}

impl GoogleDriveClient {
    pub fn from_env() -> Option<Self> {
        let client_id = env::var("GOOGLE_CLIENT_ID").ok()?.trim().to_string();
        let client_secret = env::var("GOOGLE_CLIENT_SECRET").ok()?.trim().to_string();
        let refresh_token = env::var("GOOGLE_REFRESH_TOKEN").ok()?.trim().to_string();
        if client_id.is_empty() || client_secret.is_empty() || refresh_token.is_empty() {
            return None;
        }
        let http = Client::builder()
            .user_agent("learnsql-data-repository/1.0")
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .ok()?;
        Some(Self {
            http,
            client_id,
            client_secret,
            refresh_token,
        })
    }

    async fn get_access_token(&self) -> Result<String, String> {
        let params = [
            ("client_id", &self.client_id),
            ("client_secret", &self.client_secret),
            ("refresh_token", &self.refresh_token),
            ("grant_type", &"refresh_token".to_string()),
        ];
        let response = self
            .http
            .post("https://oauth2.googleapis.com/token")
            .form(&params)
            .send()
            .await
            .map_err(|err| format!("Google OAuth request failed: {err}"))?
            .error_for_status()
            .map_err(|err| format!("Google OAuth response failed status: {err}"))?
            .json::<TokenResponse>()
            .await
            .map_err(|err| format!("Failed to parse Google access token JSON: {err}"))?;
        Ok(response.access_token)
    }

    async fn get_metadata(&self, file_id: &str) -> Result<GoogleDriveFileMetadata, String> {
        validate_file_id(file_id)?;
        let access_token = self.get_access_token().await?;
        let url = format!("https://www.googleapis.com/drive/v3/files/{file_id}");
        let response = self
            .http
            .get(&url)
            .query(&[("fields", "name,size,mimeType")])
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|err| format!("Google Drive metadata API request failed: {err}"))?
            .error_for_status()
            .map_err(|err| format!("Google Drive metadata request returned error status: {err}"))?
            .json::<GoogleDriveFileMetadata>()
            .await
            .map_err(|err| format!("Failed to parse Google Drive metadata JSON: {err}"))?;
        Ok(response)
    }

    pub async fn download<F>(
        &self,
        file_id: &str,
        target: &PathBuf,
        max_bytes: u64,
        mut progress_callback: F,
    ) -> Result<(), String>
    where
        F: FnMut(u64) + Send + 'static,
    {
        validate_file_id(file_id)?;
        let access_token = self.get_access_token().await?;
        let url = format!("https://www.googleapis.com/drive/v3/files/{file_id}");
        let response = self
            .http
            .get(&url)
            .query(&[("alt", "media")])
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|err| format!("Google Drive download API request failed: {err}"))?
            .error_for_status()
            .map_err(|err| format!("Google Drive download returned error status: {err}"))?;

        if response
            .content_length()
            .is_some_and(|size| size > max_bytes)
        {
            return Err(format!(
                "Google Drive file exceeds the configured {} byte limit",
                max_bytes
            ));
        }

        let parent = target
            .parent()
            .ok_or_else(|| "Repository path is invalid".to_string())?;
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| error.to_string())?;
        let mut output = tokio::fs::File::create(target)
            .await
            .map_err(|error| error.to_string())?;

        let mut stream = response.bytes_stream();
        let mut bytes = 0_u64;
        let mut last_reported = 0_u64;

        while let Some(chunk) = stream.next().await {
            let chunk =
                chunk.map_err(|err| format!("Google Drive chunk download failed: {err}"))?;
            bytes = bytes.saturating_add(chunk.len() as u64);
            if bytes > max_bytes {
                return Err(format!(
                    "Google Drive file exceeds the configured {} byte limit",
                    max_bytes
                ));
            }
            output
                .write_all(&chunk)
                .await
                .map_err(|error| error.to_string())?;

            // Report progress every 1 MB
            if bytes.saturating_sub(last_reported) >= 1024 * 1024 {
                last_reported = bytes;
                progress_callback(bytes);
            }
        }
        output.flush().await.map_err(|error| error.to_string())?;
        progress_callback(bytes);
        Ok(())
    }

    async fn download_with_progress(
        &self,
        file_id: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String> {
        validate_file_id(file_id)?;
        let access_token = self.get_access_token().await?;
        let url = format!("https://www.googleapis.com/drive/v3/files/{file_id}");
        let response = self
            .http
            .get(&url)
            .query(&[("alt", "media")])
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|error| format!("Google Drive download API request failed: {error}"))?
            .error_for_status()
            .map_err(|error| format!("Google Drive download returned error status: {error}"))?;
        if response
            .content_length()
            .is_some_and(|size| size > max_bytes)
        {
            return Err(format!(
                "Google Drive file exceeds the configured {} byte limit",
                max_bytes
            ));
        }
        let parent = target
            .parent()
            .ok_or_else(|| "Repository path is invalid".to_string())?;
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| error.to_string())?;
        let mut output = tokio::fs::File::create(target)
            .await
            .map_err(|error| error.to_string())?;
        let mut stream = response.bytes_stream();
        let mut bytes = 0_u64;
        while let Some(chunk) = stream.next().await {
            let chunk =
                chunk.map_err(|error| format!("Google Drive chunk download failed: {error}"))?;
            bytes = bytes.saturating_add(chunk.len() as u64);
            if bytes > max_bytes {
                return Err(format!(
                    "Google Drive file exceeds the configured {} byte limit",
                    max_bytes
                ));
            }
            output
                .write_all(&chunk)
                .await
                .map_err(|error| error.to_string())?;
            progress.report(bytes as i64).await?;
        }
        output.flush().await.map_err(|error| error.to_string())?;
        progress.report(bytes as i64).await
    }
}

fn configured_max_bytes() -> u64 {
    env::var("GOOGLE_DRIVE_IMPORT_MAX_BYTES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_MAX_BYTES)
}

fn source_key(file_id: &str) -> String {
    format!("google_drive:{file_id}")
}

pub fn validate_file_id(file_id: &str) -> Result<(), String> {
    let file_id = file_id.trim();
    if file_id.is_empty() {
        return Err("Google Drive File ID cannot be empty".to_string());
    }
    // Google Drive File ID syntax validation: standard IDs are 25-50 characters, containing alphanumeric, underscores, hyphens.
    if file_id.len() < 10 || file_id.len() > 100 {
        return Err("Invalid Google Drive File ID length".to_string());
    }
    if !file_id
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
    {
        return Err("Google Drive File ID contains invalid characters".to_string());
    }
    Ok(())
}

pub fn is_zip_download(path: &Path) -> Result<bool, String> {
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut signature = [0_u8; 4];
    match file.read_exact(&mut signature) {
        Ok(()) => Ok(matches!(
            signature,
            [b'P', b'K', 3, 4] | [b'P', b'K', 5, 6] | [b'P', b'K', 7, 8]
        )),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

#[derive(Clone)]
pub struct GoogleDriveDownloadProvider {
    client: GoogleDriveClient,
}

impl GoogleDriveDownloadProvider {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            client: GoogleDriveClient::from_env().ok_or_else(|| {
                "Google Drive import is not configured on the worker instance".to_string()
            })?,
        })
    }
}

#[async_trait::async_trait]
impl crate::application::ports::google_drive_job::GoogleDriveImporter
    for GoogleDriveDownloadProvider
{
    async fn download(
        &self,
        file_id: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String> {
        self.client
            .download_with_progress(file_id, target, max_bytes, progress)
            .await
    }
}

#[cfg(test)]

mod tests {
    use super::{validate_file_id, GoogleDriveImportManager};
    use crate::application::ports::raw::MockRawRepository;
    use sqlx::postgres::PgPoolOptions;
    use std::sync::Arc;
    use uuid::Uuid;

    fn manager(raw_repo: MockRawRepository) -> GoogleDriveImportManager {
        GoogleDriveImportManager::new(
            PgPoolOptions::new()
                .connect_lazy("postgres://learnsql:learnsql_password@localhost:5432/learnsql_db")
                .unwrap(),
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
