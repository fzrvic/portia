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
use tokio::{
    io::AsyncWriteExt,
    sync::{mpsc, Semaphore},
};
use uuid::Uuid;

use crate::{
    models::{DatasetImportJob, KaggleFile, KaggleSearchResult, RawAsset},
    services::repository,
};

const QUEUE_CAPACITY: usize = 32;
const MAX_CONCURRENT_IMPORTS: usize = 1;
const SEARCH_LIMIT: usize = 10;
const DEFAULT_MAX_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct KaggleImportManager {
    pool: PgPool,
    client: Option<KaggleClient>,
    max_bytes: u64,
    queue: mpsc::Sender<Uuid>,
}

#[derive(Clone)]
struct KaggleClient {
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
    pub fn new(pool: PgPool) -> Self {
        let (queue, receiver) = mpsc::channel(QUEUE_CAPACITY);
        let manager = Self {
            pool,
            client: KaggleClient::from_env(),
            max_bytes: configured_max_bytes(),
            queue,
        };
        manager.start_dispatcher(receiver);
        manager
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
        let already_imported: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM raw_assets WHERE workspace_id = $1 AND metadata->>'source_key' = $2)",
        )
        .bind(workspace_id)
        .bind(&source_key)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        if already_imported {
            return Err("This Kaggle file is already in the repository".to_string());
        }

        let metadata = source_metadata(&asset, &source_key);
        let job = sqlx::query_as::<_, DatasetImportJob>(
            "INSERT INTO dataset_import_jobs (workspace_id, status, dataset_ref, file_name, display_name, description, source_metadata, max_bytes, terms_acknowledged_at) VALUES ($1, 'QUEUED', $2, $3, $4, $5, $6, $7, NOW()) RETURNING *",
        )
        .bind(workspace_id)
        .bind(&asset.result.dataset_ref)
        .bind(&asset.file.name)
        .bind(display_name)
        .bind(description)
        .bind(metadata)
        .bind(self.max_bytes as i64)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;

        if self.queue.try_send(job.id).is_err() {
            let _ = sqlx::query("DELETE FROM dataset_import_jobs WHERE id = $1")
                .bind(job.id)
                .execute(&self.pool)
                .await;
            return Err("Kaggle import queue is full; try again shortly".to_string());
        }
        Ok(job)
    }

    pub async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetImportJob>, sqlx::Error> {
        sqlx::query_as::<_, DatasetImportJob>(
            "SELECT * FROM dataset_import_jobs WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn recover(&self) -> Result<usize, sqlx::Error> {
        let interrupted = sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM dataset_import_jobs WHERE status IN ('QUEUED', 'RUNNING')",
        )
        .fetch_all(&self.pool)
        .await?;
        for id in &interrupted {
            cleanup_temporary_files(*id).await;
        }
        sqlx::query(
            "UPDATE dataset_import_jobs SET status = 'FAILED', completed_at = NOW(), error_message = 'Import interrupted by API restart' WHERE status IN ('QUEUED', 'RUNNING')",
        )
        .execute(&self.pool)
        .await?;
        Ok(interrupted.len())
    }

    fn client(&self) -> Result<&KaggleClient, String> {
        self.client.as_ref().ok_or_else(|| {
            "Kaggle import is not configured. Set KAGGLE_API_TOKEN on the API container."
                .to_string()
        })
    }

    fn start_dispatcher(&self, mut receiver: mpsc::Receiver<Uuid>) {
        let manager = self.clone();
        tokio::spawn(async move {
            let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_IMPORTS));
            while let Some(job_id) = receiver.recv().await {
                let Ok(permit) = semaphore.clone().acquire_owned().await else {
                    break;
                };
                let manager = manager.clone();
                tokio::spawn(async move {
                    manager.run(job_id).await;
                    drop(permit);
                });
            }
        });
    }

    async fn run(&self, job_id: Uuid) {
        if let Err(error) = self.run_inner(job_id).await {
            cleanup_temporary_files(job_id).await;
            let _ = sqlx::query(
                "UPDATE dataset_import_jobs SET status = 'FAILED', completed_at = NOW(), error_message = $2 WHERE id = $1 AND status IN ('QUEUED', 'RUNNING')",
            )
            .bind(job_id)
            .bind(error)
            .execute(&self.pool)
            .await;
        }
    }

    async fn run_inner(&self, job_id: Uuid) -> Result<(), String> {
        let job = sqlx::query_as::<_, DatasetImportJob>(
            "UPDATE dataset_import_jobs SET status = 'RUNNING', started_at = NOW(), error_message = NULL, bytes_downloaded = 0 WHERE id = $1 AND status = 'QUEUED' RETURNING *",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Kaggle import job is not queued".to_string())?;

        let client = self.client()?;
        let temporary = temporary_path(job.id);
        client
            .download(
                &job.dataset_ref,
                &job.file_name,
                &temporary,
                job.max_bytes as u64,
                |bytes| {
                    let pool = self.pool.clone();
                    async move {
                        sqlx::query(
                            "UPDATE dataset_import_jobs SET bytes_downloaded = $2 WHERE id = $1",
                        )
                        .bind(job_id)
                        .bind(bytes as i64)
                        .execute(&pool)
                        .await
                        .map_err(|error| error.to_string())?;
                        Ok(())
                    }
                },
            )
            .await?;

        let archive = is_zip_download(&temporary)?;
        let raw_asset_id = Uuid::new_v4();
        let original_name = if archive {
            format!("{}.zip", job.file_name)
        } else {
            job.file_name.clone()
        };
        let target = repository::original_path(raw_asset_id, &original_name)?;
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
            repository::unpack_or_copy(raw_for_extract, &target_for_extract)
        })
        .await
        .map_err(|error| error.to_string())??;
        let files =
            tokio::task::spawn_blocking(move || repository::discover_raw_files(raw_asset_id))
                .await
                .map_err(|error| error.to_string())??;
        if files.is_empty() {
            return Err("No supported data files (CSV, Parquet, JSONL, SQLite) found in Kaggle asset".to_string());
        }
        let mut source_metadata = job.source_metadata.clone();
        if archive {
            source_metadata["archive"] = Value::Bool(true);
        }
        sqlx::query_as::<_, RawAsset>("INSERT INTO raw_assets (id, workspace_id, name, description, source_type, original_path, metadata) VALUES ($1, $2, $3, $4, 'KAGGLE', $5, $6) RETURNING *")
            .bind(raw_asset_id).bind(job.workspace_id).bind(&job.display_name).bind(&job.description).bind(target.to_string_lossy().to_string()).bind(&source_metadata).fetch_one(&self.pool).await.map_err(|error| error.to_string())?;
        for (relative_path, format, size_bytes) in files {
            sqlx::query("INSERT INTO raw_files (raw_asset_id, relative_path, format, size_bytes) VALUES ($1, $2, $3, $4)")
                .bind(raw_asset_id).bind(relative_path).bind(format).bind(size_bytes).execute(&self.pool).await.map_err(|error| error.to_string())?;
        }
        sqlx::query(
            "UPDATE dataset_import_jobs SET status = 'COMPLETED', raw_asset_id = $2, source_metadata = $3, completed_at = NOW(), error_message = NULL WHERE id = $1",
        )
        .bind(job.id)
        .bind(raw_asset_id)
        .bind(source_metadata)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}

impl KaggleClient {
    fn from_env() -> Option<Self> {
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

    async fn download<F, Fut>(
        &self,
        dataset_ref: &str,
        file_name: &str,
        target: &PathBuf,
        max_bytes: u64,
        mut progress: F,
    ) -> Result<(), String>
    where
        F: FnMut(u64) -> Fut,
        Fut: std::future::Future<Output = Result<(), String>>,
    {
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
        let mut next_progress = 1024 * 1024;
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
            if bytes >= next_progress {
                progress(bytes).await?;
                next_progress = bytes.saturating_add(1024 * 1024);
            }
        }
        output.flush().await.map_err(|error| error.to_string())?;
        progress(bytes).await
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

fn temporary_path(job_id: Uuid) -> PathBuf {
    PathBuf::from(format!(
        "./data/env_storage/repository/{job_id}.kaggle.part"
    ))
}

async fn cleanup_temporary_files(job_id: Uuid) {
    let _ = tokio::fs::remove_file(temporary_path(job_id)).await;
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

fn is_zip_download(path: &Path) -> Result<bool, String> {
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
    [".csv", ".jsonl", ".ndjson", ".parquet", ".sqlite", ".sqlite3", ".db", ".zip"]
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

#[cfg(test)]
mod tests {
    use std::io::Write;
    use super::{
        importable_files, is_importable_name, is_sqlite_name, is_zip_download, source_key,
        validate_dataset_ref,
    };
    use serde_json::json;

    #[test]
    fn accepts_broad_dataset_file_formats_and_safe_refs() {
        assert!(is_sqlite_name("analytics.SQLITE3"));
        assert!(is_sqlite_name("data.db"));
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
