use std::{
    env,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

use chrono::Utc;
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde_json::{json, Value};
use sqlx::PgPool;

use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::application::ports::{
    import_progress::ImportProgress,
    raw::{
        KaggleFileRecord as KaggleFile, KaggleSearchResultRecord as KaggleSearchResult,
        RawRepository,
    },
    raw_job::DatasetImportJobRecord as DatasetImportJob,
};

pub use crate::application::ports::raw::{KaggleFileRecord, KaggleSearchResultRecord};

const SEARCH_LIMIT: usize = 10;
const DEFAULT_MAX_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct KaggleImportManager {
    pool: PgPool,
    raw_repo: Arc<dyn RawRepository>,
    client: Option<KaggleClient>,
    max_bytes: u64,
    workflow_outbox: Option<
        std::sync::Arc<
            dyn crate::application::ports::task_dispatch::WorkflowDispatchOutboxRepository,
        >,
    >,
}

#[derive(Clone)]
pub struct KaggleClient {
    http: Client,
    api_url: Url,
    token: String,
}

#[derive(Clone)]
struct KaggleAsset {
    result: KaggleSearchResult,
    file: KaggleFile,
}

impl KaggleImportManager {
    pub fn new(pool: PgPool, raw_repo: Arc<dyn RawRepository>) -> Self {
        Self {
            pool,
            raw_repo,
            client: KaggleClient::from_env(),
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

    pub async fn search(&self, title: &str) -> Result<Vec<KaggleSearchResult>, String> {
        self.client()?.search(title).await
    }

    pub async fn submit(
        &self,
        workspace_id: Uuid,
        dataset_ref: String,
        file_name: String,
        display_name: String,
        description: Option<String>,
    ) -> Result<DatasetImportJob, String> {
        let asset = self.client()?.asset(&dataset_ref, &file_name).await?;
        let source_key = source_key(&asset.result.dataset_ref, &asset.file.name);
        self.ensure_source_not_imported(workspace_id, &source_key)
            .await?;

        let metadata = source_metadata(&asset, &source_key);
        let raw_job_repo =
            crate::infrastructure::postgres::PostgresRawJobRepository::new(self.pool.clone());
        use crate::application::ports::raw_job::RawJobRepository;
        let job = raw_job_repo
            .create_kaggle_import_job(
                Uuid::new_v4(),
                workspace_id,
                &asset.result.dataset_ref,
                &asset.file.name,
                &display_name,
                description.as_deref(),
                metadata,
                self.max_bytes as i64,
            )
            .await
            .map_err(|error| error.to_string())?;

        if let Some(outbox) = &self.workflow_outbox {
            let command = crate::domain::tasks::KaggleRawImportCommand::new(
                job.id,
                workspace_id,
                &job.dataset_ref,
                &job.file_name,
                &job.display_name,
                job.description.clone(),
                job.source_metadata.clone(),
                job.max_bytes as u64,
            )?;
            let workflow_id = crate::application::durable_tasks::DurableTaskKind::KaggleRawImport
                .format_workflow_id(job.id);
            let dispatch_envelope =
                crate::application::ports::task_dispatch::WorkflowDispatchEnvelope::from_command(
                    crate::application::durable_tasks::DurableTaskKind::KaggleRawImport,
                    job.id,
                    workspace_id,
                    workflow_id,
                    &command,
                )?;
            if let Err(error) = outbox.enqueue(&dispatch_envelope).await {
                let _ = raw_job_repo.fail_kaggle_import_job(job.id, &error).await;
                return Err(error);
            }
        }

        Ok(job)
    }

    pub async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetImportJob>, String> {
        let raw_job_repo =
            crate::infrastructure::postgres::PostgresRawJobRepository::new(self.pool.clone());
        use crate::application::ports::raw_job::RawJobRepository;
        raw_job_repo
            .get_kaggle_import_job(workspace_id, job_id)
            .await
    }

    pub async fn fail(&self, job_id: Uuid, error: &str) -> Result<(), String> {
        let raw_job_repo =
            crate::infrastructure::postgres::PostgresRawJobRepository::new(self.pool.clone());
        use crate::application::ports::raw_job::RawJobRepository;
        raw_job_repo.fail_kaggle_import_job(job_id, error).await
    }

    pub async fn recover(&self) -> Result<usize, sqlx::Error> {
        Ok(0)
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
            return Err("This Kaggle file is already in the repository".to_string());
        }
        Ok(())
    }

    fn client(&self) -> Result<&KaggleClient, String> {
        self.client.as_ref().ok_or_else(|| {
            "Kaggle import is not configured. Set KAGGLE_API_TOKEN on the API container."
                .to_string()
        })
    }
}

impl KaggleClient {
    pub fn from_env() -> Option<Self> {
        let token = env::var("KAGGLE_API_TOKEN").ok()?.trim().to_string();
        if token.is_empty() {
            return None;
        }
        let api_url = Url::parse("https://www.kaggle.com/api/v1/").ok()?;
        let http = Client::builder()
            .user_agent("learnsql-data-repository/1.0")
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

    async fn search(&self, title: &str) -> Result<Vec<KaggleSearchResult>, String> {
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

    async fn asset(&self, dataset_ref: &str, file_name: &str) -> Result<KaggleAsset, String> {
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

    async fn dataset(&self, dataset_ref: &str) -> Result<KaggleSearchResult, String> {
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

    async fn files(&self, dataset_ref: &str) -> Result<Vec<KaggleFile>, String> {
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

    async fn download_with_progress(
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

    fn request(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .get(self.api_url.join(path).expect("constant Kaggle API path"))
            .bearer_auth(&self.token)
    }
}

fn configured_max_bytes() -> u64 {
    env::var("KAGGLE_IMPORT_MAX_BYTES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_MAX_BYTES)
}

fn source_key(dataset_ref: &str, file_name: &str) -> String {
    format!("kaggle:{dataset_ref}:{file_name}")
}

fn source_metadata(asset: &KaggleAsset, source_key: &str) -> Value {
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

fn validate_dataset_ref(dataset_ref: &str) -> Result<(), String> {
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

fn is_zip_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".zip")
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

fn is_importable_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        ".csv", ".jsonl", ".ndjson", ".parquet", ".sqlite", ".sqlite3", ".db", ".zip",
    ]
    .iter()
    .any(|extension| lower.ends_with(&**extension))
}

fn importable_files(value: &Value) -> Vec<KaggleFile> {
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

fn search_result(dataset_ref: &str, source: &Value, files: Vec<KaggleFile>) -> KaggleSearchResult {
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

fn value_array(value: &Value, keys: &[&str]) -> Option<Vec<Value>> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_array).cloned())
}

fn string_at(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| match value.get(*key) {
        Some(Value::String(value)) if !value.trim().is_empty() => Some(value.clone()),
        Some(Value::Number(value)) => Some(value.to_string()),
        _ => None,
    })
}

fn number_at(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_u64))
}

fn kaggle_error(error: reqwest::Error) -> String {
    error
        .status()
        .map(|status| format!("Kaggle request failed ({status})"))
        .unwrap_or_else(|| format!("Kaggle request failed: {error}"))
}

#[derive(Clone)]
pub struct KaggleDownloadProvider {
    client: KaggleClient,
}

impl KaggleDownloadProvider {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            client: KaggleClient::from_env_or_err()?,
        })
    }
}

#[async_trait::async_trait]
impl crate::application::ports::raw_job::KaggleImporter for KaggleDownloadProvider {
    async fn download(
        &self,
        dataset_ref: &str,
        file_name: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String> {
        self.client
            .download_with_progress(dataset_ref, file_name, target, max_bytes, progress)
            .await
    }
}

#[cfg(test)]

mod tests {
    use super::{
        importable_files, is_importable_name, is_zip_download, source_key, validate_dataset_ref,
        KaggleImportManager,
    };
    use crate::application::ports::raw::MockRawRepository;
    use serde_json::json;
    use sqlx::postgres::PgPoolOptions;
    use std::io::Write;
    use std::sync::Arc;
    use uuid::Uuid;

    fn manager(raw_repo: MockRawRepository) -> KaggleImportManager {
        KaggleImportManager::new(
            PgPoolOptions::new()
                .connect_lazy("postgres://learnsql:learnsql_password@localhost:5432/learnsql_db")
                .unwrap(),
            Arc::new(raw_repo),
        )
    }

    #[tokio::test]
    async fn rejects_an_existing_kaggle_source_key() {
        let workspace_id = Uuid::new_v4();
        let mut raw_repo = MockRawRepository::new();
        raw_repo
            .expect_has_source_key()
            .with(
                mockall::predicate::eq(workspace_id),
                mockall::predicate::eq("kaggle:owner/data:data.csv"),
            )
            .returning(|_, _| Box::pin(async { Ok(true) }));

        let error = manager(raw_repo)
            .ensure_source_not_imported(workspace_id, "kaggle:owner/data:data.csv")
            .await
            .unwrap_err();

        assert_eq!(error, "This Kaggle file is already in the repository");
    }

    #[tokio::test]
    async fn propagates_kaggle_source_key_lookup_failure() {
        let mut raw_repo = MockRawRepository::new();
        raw_repo
            .expect_has_source_key()
            .returning(|_, _| Box::pin(async { Err("raw lookup failed".to_string()) }));

        let error = manager(raw_repo)
            .ensure_source_not_imported(Uuid::new_v4(), "kaggle:owner/data:data.csv")
            .await
            .unwrap_err();

        assert_eq!(error, "raw lookup failed");
    }

    #[test]
    fn accepts_broad_dataset_file_formats_and_safe_refs() {
        assert!(is_importable_name("analytics.SQLITE3"));
        assert!(is_importable_name("data.db"));
        assert!(is_importable_name("archive.zip"));
        assert!(is_importable_name("data.csv"));
        assert!(is_importable_name("transactions.parquet"));
        assert!(is_importable_name("events.jsonl"));
        assert!(validate_dataset_ref("owner/data-set_1").is_ok());
        assert!(validate_dataset_ref("owner/data/extra").is_err());
        assert_eq!(
            source_key("owner/data", "data.db"),
            "kaggle:owner/data:data.db"
        );
    }

    #[test]
    fn detects_zip_downloads_by_contents() {
        let directory =
            std::env::temp_dir().join(format!("learnsql-kaggle-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let archive_path = directory.join("database.sqlite");
        let sqlite_path = directory.join("database.zip");
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&archive_path).unwrap());
        writer
            .start_file("database.sqlite", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"SQLite format 3\0").unwrap();
        writer.finish().unwrap();
        std::fs::write(&sqlite_path, b"SQLite format 3\0").unwrap();
        assert!(is_zip_download(&archive_path).unwrap());
        assert!(!is_zip_download(&sqlite_path).unwrap());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn reads_importable_files_from_kaggles_file_listing() {
        let files = importable_files(&json!({
            "datasetFiles": [
                {"name": "database.sqlite", "totalBytes": 42},
                {"name": "archive.zip", "totalBytes": 84},
                {"name": "notes.csv", "totalBytes": 21},
                {"name": "metrics.parquet", "totalBytes": 105}
            ]
        }));
        assert_eq!(files.len(), 4);
        assert_eq!(files[0].name, "database.sqlite");
        assert_eq!(files[0].size_bytes, Some(42));
        assert_eq!(files[1].name, "archive.zip");
        assert_eq!(files[2].name, "notes.csv");
        assert_eq!(files[3].name, "metrics.parquet");
    }
}
