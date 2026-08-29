use std::{
    env,
    io::Read,
    path::{Path, PathBuf},
};

use chrono::Utc;
use futures_util::StreamExt;
use reqwest::Client;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::{
    application::ports::google_drive_job::{
        GoogleDriveImportJobRecord as GoogleDriveImportJob, GoogleDriveJobRepository,
    },
    infrastructure::storage::raw,
};

const DEFAULT_MAX_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB

#[derive(Clone)]
pub struct GoogleDriveImportManager {
    pool: PgPool,
    client: Option<GoogleDriveClient>,
    max_bytes: u64,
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
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            client: GoogleDriveClient::from_env(),
            max_bytes: configured_max_bytes(),
        }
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
        let already_imported: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM raw_assets WHERE workspace_id = $1 AND metadata->>'source_key' = $2)",
        )
        .bind(workspace_id)
        .bind(&source_key)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        if already_imported {
            return Err("This Google Drive file is already in the repository".to_string());
        }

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

    fn client(&self) -> Result<&GoogleDriveClient, String> {
        self.client.as_ref().ok_or_else(|| {
            "Google Drive import is not configured. Set GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, and GOOGLE_REFRESH_TOKEN on the API container."
                .to_string()
        })
    }

    async fn run_inner(&self, job_id: Uuid) -> Result<(), String> {
        let job_repo = crate::infrastructure::postgres::PostgresGoogleDriveJobRepository::new(
            self.pool.clone(),
        );
        use crate::application::ports::google_drive_job::GoogleDriveJobRepository;
        let job = job_repo
            .start_google_drive_import_job(job_id)
            .await
            .map_err(|error| error.to_string())?;
        let Some(job) = job else {
            return Ok(());
        };

        let client = self.client()?;
        let temporary = temporary_path(job.id);

        // Setup range downloading stream and progress callback
        let pool_for_progress = self.pool.clone();
        let progress_callback = move |bytes_downloaded| {
            let pool = pool_for_progress.clone();
            tokio::spawn(async move {
                let repo =
                    crate::infrastructure::postgres::PostgresGoogleDriveJobRepository::new(pool);
                let _ = repo
                    .update_google_drive_import_progress(job_id, bytes_downloaded as i64)
                    .await;
            });
        };

        client
            .download(
                &job.file_id,
                &temporary,
                job.max_bytes as u64,
                progress_callback,
            )
            .await?;

        let archive = is_zip_download(&temporary)?;
        let raw_asset_id = Uuid::new_v4();
        let target = raw::original_path(raw_asset_id, &job.file_name)?;
        let parent = target
            .parent()
            .ok_or_else(|| "Repository path is invalid".to_string())?;
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| error.to_string())?;
        tokio::fs::rename(&temporary, &target)
            .await
            .map_err(|error| error.to_string())?;

        let raw_for_extract = raw_asset_id;
        let target_for_extract = target.clone();
        tokio::task::spawn_blocking(move || {
            raw::unpack_or_copy(raw_for_extract, &target_for_extract)
        })
        .await
        .map_err(|error| error.to_string())??;

        let files = tokio::task::spawn_blocking(move || raw::discover_raw_files(raw_asset_id))
            .await
            .map_err(|error| error.to_string())??;
        if files.is_empty() {
            return Err(
                "No supported data files (CSV, Parquet, JSONL, SQLite) found in Google Drive asset"
                    .to_string(),
            );
        }

        let mut source_metadata = job.source_metadata.clone();
        if archive {
            source_metadata["archive"] = Value::Bool(true);
        }

        let raw_repo =
            crate::infrastructure::postgres::PostgresRawRepository::new(self.pool.clone());
        use crate::application::ports::raw::RawRepository;
        raw_repo
            .create_raw_asset(
                raw_asset_id,
                job.workspace_id,
                job.display_name.clone(),
                job.description.clone(),
                "GOOGLE_DRIVE",
                target.to_string_lossy().to_string(),
                source_metadata.clone(),
                files,
            )
            .await
            .map_err(|error| error.to_string())?;

        raw::upload_asset(raw_asset_id).await?;
        tokio::fs::remove_dir_all(raw::raw_dir(raw_asset_id))
            .await
            .map_err(|error| error.to_string())?;

        let job_repo = crate::infrastructure::postgres::PostgresGoogleDriveJobRepository::new(
            self.pool.clone(),
        );
        job_repo
            .complete_google_drive_import_job(job.id, raw_asset_id, source_metadata)
            .await
            .map_err(|error| error.to_string())?;

        Ok(())
    }
}

pub async fn execute_import(pool: &PgPool, job_id: Uuid) -> Result<(), String> {
    let manager = GoogleDriveImportManager::new(pool.clone());
    match manager.run_inner(job_id).await {
        Ok(()) => Ok(()),
        Err(error) => {
            cleanup_temporary_files(job_id).await;
            let job_repo = crate::infrastructure::postgres::PostgresGoogleDriveJobRepository::new(
                pool.clone(),
            );
            let _ = job_repo.fail_google_drive_import_job(job_id, &error).await;
            Err(error)
        }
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
}

fn configured_max_bytes() -> u64 {
    env::var("GOOGLE_DRIVE_IMPORT_MAX_BYTES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_MAX_BYTES)
}

pub fn temporary_path(job_id: Uuid) -> PathBuf {
    PathBuf::from(format!(
        "./data/env_storage/repository/{job_id}.google_drive.part"
    ))
}

async fn cleanup_temporary_files(job_id: Uuid) {
    let _ = tokio::fs::remove_file(temporary_path(job_id)).await;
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
pub struct PostgresGoogleDriveImporter {
    pool: PgPool,
}

impl PostgresGoogleDriveImporter {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl crate::application::ports::google_drive_job::GoogleDriveImporter
    for PostgresGoogleDriveImporter
{
    async fn execute_import(&self, job_id: Uuid) -> Result<(), String> {
        execute_import(&self.pool, job_id).await
    }
}

#[cfg(test)]

mod tests {
    use super::validate_file_id;

    #[test]
    fn validates_google_drive_file_id() {
        assert!(validate_file_id("1a2b3c4d5e6f7g8h9i0j_KLMNOPQRST_uvwxyz-abc").is_ok());
        assert!(validate_file_id("").is_err());
        assert!(validate_file_id("short").is_err());
        assert!(validate_file_id("invalid/char/here").is_err());
    }
}
