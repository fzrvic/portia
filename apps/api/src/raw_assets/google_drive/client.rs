use std::{
    env,
    path::{Path, PathBuf},
};

use futures_util::StreamExt;
use reqwest::Client;
use serde::Deserialize;
use tokio::io::AsyncWriteExt;

use crate::raw_assets::progress::ImportProgress;

const DEFAULT_MAX_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB

#[derive(Clone)]
pub struct GoogleDriveClient {
    http: Client,
    client_id: String,
    client_secret: String,
    refresh_token: String,
}

#[derive(Deserialize, Debug, Clone)]
pub(super) struct TokenResponse {
    access_token: String,
}

#[derive(Deserialize, Debug, Clone)]
pub struct GoogleDriveFileMetadata {
    pub(super) name: String,
    #[serde(default)]
    pub(super) size: Option<String>,
    #[serde(rename = "mimeType")]
    pub(super) mime_type: Option<String>,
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
            .user_agent("portia-data-repository/1.0")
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

    pub(super) async fn get_access_token(&self) -> Result<String, String> {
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

    pub(super) async fn get_metadata(
        &self,
        file_id: &str,
    ) -> Result<GoogleDriveFileMetadata, String> {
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

    pub(super) async fn download_with_progress(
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

pub(super) fn configured_max_bytes() -> u64 {
    env::var("GOOGLE_DRIVE_IMPORT_MAX_BYTES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_MAX_BYTES)
}

pub(super) fn source_key(file_id: &str) -> String {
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

pub use crate::raw_assets::archive::is_zip_download;

#[derive(Clone)]
pub struct GoogleDriveDownloadProvider {
    client: Option<GoogleDriveClient>,
}

impl GoogleDriveDownloadProvider {
    pub fn from_env() -> Self {
        Self {
            client: GoogleDriveClient::from_env(),
        }
    }
}

#[async_trait::async_trait]
impl crate::raw_assets::GoogleDriveImporter for GoogleDriveDownloadProvider {
    async fn download(
        &self,
        file_id: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String> {
        self.client
            .as_ref()
            .ok_or_else(|| "Google Drive import is not configured on the worker instance".to_string())?
            .download_with_progress(file_id, target, max_bytes, progress)
            .await
    }
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait GoogleDriveSubmissionClient: Send + Sync {
    async fn get_metadata(&self, file_id: &str) -> Result<GoogleDriveFileMetadata, String>;
}
#[async_trait::async_trait]
impl GoogleDriveSubmissionClient for GoogleDriveClient {
    async fn get_metadata(&self, file_id: &str) -> Result<GoogleDriveFileMetadata, String> {
        GoogleDriveClient::get_metadata(self, file_id).await
    }
}

#[cfg(test)]
mod download_provider_tests {
    use super::*;
    use crate::raw_assets::progress::MockImportProgress;
    use crate::raw_assets::GoogleDriveImporter;

    #[tokio::test]
    async fn download_reports_missing_credentials() {
        let provider = GoogleDriveDownloadProvider { client: None };
        let progress = MockImportProgress::new();
        let target = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let error = provider
            .download("file-id", &target, 1024, &progress)
            .await
            .unwrap_err();

        assert_eq!(error, "Google Drive import is not configured on the worker instance");
        assert!(!target.exists());
    }
}
