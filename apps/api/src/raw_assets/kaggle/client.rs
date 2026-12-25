use std::{
    env,
    path::{Path, PathBuf},
};

use chrono::Utc;
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde_json::{json, Value};

use tokio::io::AsyncWriteExt;

use crate::raw_assets::progress::ImportProgress;
use crate::raw_assets::{KaggleRemoteFile as KaggleFile, KaggleSearchResult};

pub use crate::raw_assets::{
    KaggleRemoteFile as KaggleFileRecord, KaggleSearchResult as KaggleSearchResultRecord,
};

const SEARCH_LIMIT: usize = 10;
const DEFAULT_MAX_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct KaggleClient {
    http: Client,
    api_url: Url,
    token: String,
}

#[derive(Clone)]
pub struct KaggleAsset {
    pub(super) result: KaggleSearchResult,
    pub(super) file: KaggleFile,
}

impl KaggleClient {
    pub fn from_env() -> Option<Self> {
        let token = env::var("KAGGLE_API_TOKEN").ok()?.trim().to_string();
        if token.is_empty() {
            return None;
        }
        let api_url = Url::parse("https://www.kaggle.com/api/v1/").ok()?;
        let http = Client::builder()
            .user_agent("portia-data-repository/1.0")
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .ok()?;
        Some(Self {
            http,
            api_url,
            token,
        })
    }

    pub fn from_env_or_err() -> Result<Self, String> {
        Self::from_env()
            .ok_or_else(|| "Kaggle API token is not configured on the worker instance".to_string())
    }

    pub(super) async fn search(&self, title: &str) -> Result<Vec<KaggleSearchResult>, String> {
        let title = title.trim();
        if title.len() < 2 {
            return Err("Enter at least two characters to search Kaggle".to_string());
        }
        let response = self
            .request("datasets/list")
            .query(&[("search", title), ("pageSize", "10")])
            .send()
            .await
            .map_err(kaggle_error)?
            .error_for_status()
            .map_err(kaggle_error)?
            .json::<Value>()
            .await
            .map_err(kaggle_error)?;
        let candidates = value_array(&response, &["datasets", "results"])
            .unwrap_or_else(|| response.as_array().cloned().unwrap_or_default());
        let has_candidates = !candidates.is_empty();
        let mut results = Vec::new();
        let mut inspected = 0;
        for candidate in candidates.into_iter().take(SEARCH_LIMIT) {
            let Some(dataset_ref) = string_at(&candidate, &["ref", "datasetRef"]) else {
                continue;
            };
            match self.files(&dataset_ref).await {
                Ok(files) => {
                    inspected += 1;
                    if !files.is_empty() {
                        results.push(search_result(&dataset_ref, &candidate, files));
                    }
                }
                Err(error) => {
                    tracing::warn!(dataset_ref, %error, "unable to list Kaggle dataset files");
                }
            }
        }
        if inspected == 0 && has_candidates {
            return Err(
                "Unable to retrieve file metadata from Kaggle. Try again shortly.".to_string(),
            );
        }
        Ok(results)
    }

    pub(super) async fn asset(
        &self,
        dataset_ref: &str,
        file_name: &str,
    ) -> Result<KaggleAsset, String> {
        validate_dataset_ref(dataset_ref)?;
        let result = self.dataset(dataset_ref).await?;
        let file = result
            .files
            .iter()
            .find(|file| file.name == file_name)
            .cloned()
            .ok_or_else(|| "Selected dataset file is no longer available on Kaggle".to_string())?;
        Ok(KaggleAsset { result, file })
    }

    pub(super) async fn dataset(&self, dataset_ref: &str) -> Result<KaggleSearchResult, String> {
        validate_dataset_ref(dataset_ref)?;
        let response = self
            .request(&format!("datasets/view/{dataset_ref}"))
            .send()
            .await
            .map_err(kaggle_error)?
            .error_for_status()
            .map_err(kaggle_error)?
            .json::<Value>()
            .await
            .map_err(kaggle_error)?;
        let source = response.get("dataset").unwrap_or(&response);
        Ok(search_result(
            dataset_ref,
            source,
            self.files(dataset_ref).await?,
        ))
    }

    pub(super) async fn files(&self, dataset_ref: &str) -> Result<Vec<KaggleFile>, String> {
        validate_dataset_ref(dataset_ref)?;
        let response = self
            .request(&format!("datasets/list/{dataset_ref}"))
            .send()
            .await
            .map_err(kaggle_error)?
            .error_for_status()
            .map_err(kaggle_error)?
            .json::<Value>()
            .await
            .map_err(kaggle_error)?;
        Ok(importable_files(&response))
    }

    pub async fn download(
        &self,
        dataset_ref: &str,
        file_name: &str,
        target: &PathBuf,
        max_bytes: u64,
    ) -> Result<(), String> {
        let response = self
            .request(&format!("datasets/download/{dataset_ref}"))
            .query(&[("filename", file_name)])
            .send()
            .await
            .map_err(kaggle_error)?
            .error_for_status()
            .map_err(kaggle_error)?;
        if response
            .content_length()
            .is_some_and(|size| size > max_bytes)
        {
            return Err(format!(
                "Kaggle file exceeds the configured {} byte limit",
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
            let chunk = chunk.map_err(kaggle_error)?;
            bytes = bytes.saturating_add(chunk.len() as u64);
            if bytes > max_bytes {
                return Err(format!(
                    "Kaggle file exceeds the configured {} byte limit",
                    max_bytes
                ));
            }
            output
                .write_all(&chunk)
                .await
                .map_err(|error| error.to_string())?;
        }
        output.flush().await.map_err(|error| error.to_string())
    }

    pub(super) async fn download_with_progress(
        &self,
        dataset_ref: &str,
        file_name: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String> {
        let response = self
            .request(&format!("datasets/download/{dataset_ref}"))
            .query(&[("filename", file_name)])
            .send()
            .await
            .map_err(kaggle_error)?
            .error_for_status()
            .map_err(kaggle_error)?;
        if response
            .content_length()
            .is_some_and(|size| size > max_bytes)
        {
            return Err(format!(
                "Kaggle file exceeds the configured {} byte limit",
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
            let chunk = chunk.map_err(kaggle_error)?;
            bytes = bytes.saturating_add(chunk.len() as u64);
            if bytes > max_bytes {
                return Err(format!(
                    "Kaggle file exceeds the configured {} byte limit",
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

    pub(super) fn request(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .get(self.api_url.join(path).expect("constant Kaggle API path"))
            .bearer_auth(&self.token)
    }
}

pub(super) fn configured_max_bytes() -> u64 {
    env::var("KAGGLE_IMPORT_MAX_BYTES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_MAX_BYTES)
}

pub(super) fn source_key(dataset_ref: &str, file_name: &str) -> String {
    format!("kaggle:{dataset_ref}:{file_name}")
}

pub(super) fn source_metadata(asset: &KaggleAsset, source_key: &str) -> Value {
    json!({
        "provider": "kaggle",
        "source_key": source_key,
        "dataset_ref": asset.result.dataset_ref,
        "file_name": asset.file.name,
        "file_size_bytes": asset.file.size_bytes,
        "archive": is_zip_name(&asset.file.name),
        "url": asset.result.url,
        "license_name": asset.result.license_name,
        "version": asset.result.version,
        "imported_at": Utc::now(),
    })
}

pub(super) fn validate_dataset_ref(dataset_ref: &str) -> Result<(), String> {
    let mut parts = dataset_ref.split('/');
    let valid_part = |part: &str| {
        !part.is_empty()
            && part.len() <= 128
            && part.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
            })
    };
    match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(slug), None) if valid_part(owner) && valid_part(slug) => Ok(()),
        _ => Err("Invalid Kaggle dataset reference".to_string()),
    }
}

pub(super) fn is_zip_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".zip")
}

pub use crate::raw_assets::archive::is_zip_download;

pub(super) fn is_importable_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        ".csv", ".jsonl", ".ndjson", ".parquet", ".sqlite", ".sqlite3", ".db", ".zip",
    ]
    .iter()
    .any(|extension| lower.ends_with(&**extension))
}

pub(super) fn importable_files(value: &Value) -> Vec<KaggleFile> {
    value_array(value, &["datasetFiles", "files"])
        .unwrap_or_default()
        .into_iter()
        .filter_map(|file| {
            let name = string_at(&file, &["name", "fileName"])?;
            is_importable_name(&name).then(|| KaggleFile {
                size_bytes: number_at(&file, &["totalBytes", "size", "sizeBytes"]),
                name,
            })
        })
        .collect()
}

pub(super) fn search_result(
    dataset_ref: &str,
    source: &Value,
    files: Vec<KaggleFile>,
) -> KaggleSearchResult {
    KaggleSearchResult {
        dataset_ref: dataset_ref.to_string(),
        title: string_at(source, &["title", "name"]).unwrap_or_else(|| dataset_ref.to_string()),
        subtitle: string_at(source, &["subtitle", "subtitleNullable", "description"]),
        url: format!("https://www.kaggle.com/datasets/{dataset_ref}"),
        license_name: string_at(source, &["licenseName", "license"]),
        version: string_at(source, &["versionNumber", "currentVersionNumber"]),
        files,
    }
}

pub(super) fn value_array(value: &Value, keys: &[&str]) -> Option<Vec<Value>> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_array).cloned())
}

pub(super) fn string_at(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| match value.get(*key) {
        Some(Value::String(value)) if !value.trim().is_empty() => Some(value.clone()),
        Some(Value::Number(value)) => Some(value.to_string()),
        _ => None,
    })
}

pub(super) fn number_at(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_u64))
}

pub(super) fn kaggle_error(error: reqwest::Error) -> String {
    error
        .status()
        .map(|status| format!("Kaggle request failed ({status})"))
        .unwrap_or_else(|| format!("Kaggle request failed: {error}"))
}

#[derive(Clone)]
pub struct KaggleDownloadProvider {
    client: Option<KaggleClient>,
}

impl KaggleDownloadProvider {
    pub fn from_env() -> Self {
        Self {
            client: KaggleClient::from_env(),
        }
    }
}

#[async_trait::async_trait]
impl crate::raw_assets::KaggleImporter for KaggleDownloadProvider {
    async fn download(
        &self,
        dataset_ref: &str,
        file_name: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String> {
        self.client
            .as_ref()
            .ok_or_else(|| "Kaggle API token is not configured on the worker instance".to_string())?
            .download_with_progress(dataset_ref, file_name, target, max_bytes, progress)
            .await
    }
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait KaggleSubmissionClient: Send + Sync {
    async fn search(&self, title: &str) -> Result<Vec<KaggleSearchResult>, String>;
    async fn asset(&self, dataset_ref: &str, file_name: &str) -> Result<KaggleAsset, String>;
}
#[async_trait::async_trait]
impl KaggleSubmissionClient for KaggleClient {
    async fn search(&self, title: &str) -> Result<Vec<KaggleSearchResult>, String> {
        KaggleClient::search(self, title).await
    }
    async fn asset(&self, dataset_ref: &str, file_name: &str) -> Result<KaggleAsset, String> {
        KaggleClient::asset(self, dataset_ref, file_name).await
    }
}

#[cfg(test)]
mod download_provider_tests {
    use super::*;
    use crate::raw_assets::progress::MockImportProgress;
    use crate::raw_assets::KaggleImporter;

    #[tokio::test]
    async fn download_reports_missing_credentials() {
        let provider = KaggleDownloadProvider { client: None };
        let progress = MockImportProgress::new();
        let target = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let error = provider
            .download("owner/dataset", "file.csv", &target, 1024, &progress)
            .await
            .unwrap_err();

        assert_eq!(error, "Kaggle API token is not configured on the worker instance");
        assert!(!target.exists());
    }
}
