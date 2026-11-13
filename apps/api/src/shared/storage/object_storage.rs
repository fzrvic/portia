use std::{
    env,
    path::{Path, PathBuf},
};

use async_trait::async_trait;
use s3::{bucket::Bucket, creds::Credentials, region::Region, BucketConfiguration};
use tokio::io::AsyncWriteExt;

#[async_trait]
pub trait ObjectStore: Send + Sync {
    async fn get_object(&self, key: &str) -> Result<Vec<u8>, String>;
    async fn delete_prefix(&self, prefix: &str) -> Result<(), String>;
    async fn delete(&self, key: &str) -> Result<(), String>;
}

#[derive(Clone)]
pub struct S3Config {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub access_key_id: String,
    pub secret_access_key: String,
}

impl S3Config {
    pub fn from_env() -> Result<Self, String> {
        Ok(Self {
            endpoint: required("S3_ENDPOINT")?,
            bucket: required("S3_BUCKET")?,
            region: env::var("S3_REGION").unwrap_or_else(|_| "us-east-1".to_string()),
            access_key_id: required("S3_ACCESS_KEY_ID")?,
            secret_access_key: required("S3_SECRET_ACCESS_KEY")?,
        })
    }

    pub fn data_url(&self, workspace_id: uuid::Uuid) -> String {
        format!("s3://{}/lake/{workspace_id}/data", self.bucket)
    }
}

pub fn is_configured() -> bool {
    S3Config::from_env().is_ok()
}

fn required(name: &str) -> Result<String, String> {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{name} must be configured"))
}

fn bucket(config: &S3Config) -> Result<Box<Bucket>, String> {
    let credentials = Credentials::new(
        Some(&config.access_key_id),
        Some(&config.secret_access_key),
        None,
        None,
        None,
    )
    .map_err(|error| error.to_string())?;
    Bucket::new(
        &config.bucket,
        Region::Custom {
            region: config.region.clone(),
            endpoint: config.endpoint.clone(),
        },
        credentials,
    )
    .map(|bucket| bucket.with_path_style())
    .map_err(|error| error.to_string())
}

pub async fn ensure_bucket() -> Result<(), String> {
    let config = S3Config::from_env()?;
    let credentials = Credentials::new(
        Some(&config.access_key_id),
        Some(&config.secret_access_key),
        None,
        None,
        None,
    )
    .map_err(|error| error.to_string())?;
    let response = Bucket::create_with_path_style(
        &config.bucket,
        Region::Custom {
            region: config.region,
            endpoint: config.endpoint,
        },
        credentials,
        BucketConfiguration::default(),
    )
    .await
    .map_err(|error| error.to_string())?;
    match response.response_code {
        200 | 409 => Ok(()),
        status => Err(format!("Unable to create S3 bucket: HTTP {status}")),
    }
}

pub fn configure_duckdb(connection: &duckdb::Connection) -> Result<Option<S3Config>, String> {
    let config = match S3Config::from_env() {
        Ok(config) => config,
        Err(_) => return Ok(None),
    };
    connection
        .execute_batch(&format!(
            "LOAD httpfs; SET s3_endpoint = {}; SET s3_use_ssl = {}; SET s3_url_style = 'path'; SET s3_access_key_id = {}; SET s3_secret_access_key = {};",
            quote(
                config
                    .endpoint
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
            ),
            if config.endpoint.starts_with("https://") { "true" } else { "false" },
            quote(&config.access_key_id),
            quote(&config.secret_access_key),
        ))
        .map_err(|error| format!("S3-compatible DuckDB storage is unavailable: {error}"))?;
    Ok(Some(config))
}

pub async fn upload_directory(prefix: &str, directory: &Path) -> Result<(), String> {
    let config = S3Config::from_env()?;
    let bucket = bucket(&config)?;
    for path in files_in(directory)? {
        let relative = path
            .strip_prefix(directory)
            .map_err(|error| error.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        let key = format!("{prefix}/{relative}");
        let mut file = tokio::fs::File::open(&path)
            .await
            .map_err(|error| error.to_string())?;
        let response = bucket
            .put_object_stream(&mut file, key)
            .await
            .map_err(|error| error.to_string())?;
        if !(200..300).contains(&response.status_code()) {
            return Err(format!(
                "Unable to upload S3 object: HTTP {}",
                response.status_code()
            ));
        }
    }
    Ok(())
}

pub async fn download_directory(prefix: &str, directory: &Path) -> Result<(), String> {
    let config = S3Config::from_env()?;
    let bucket = bucket(&config)?;
    let objects = bucket
        .list(format!("{prefix}/"), None)
        .await
        .map_err(|error| error.to_string())?;
    let mut found = false;
    for object in objects.into_iter().flat_map(|page| page.contents) {
        let relative = object
            .key
            .strip_prefix(&format!("{prefix}/"))
            .ok_or_else(|| "S3 object is outside its expected prefix".to_string())?;
        let target = directory.join(relative);
        let parent = target
            .parent()
            .ok_or_else(|| "Invalid S3 object key".to_string())?;
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| error.to_string())?;
        let mut file = tokio::fs::File::create(&target)
            .await
            .map_err(|error| error.to_string())?;
        let status = bucket
            .get_object_to_writer(&object.key, &mut file)
            .await
            .map_err(|error| error.to_string())?;
        file.flush().await.map_err(|error| error.to_string())?;
        if !(200..300).contains(&status) {
            return Err(format!("Unable to download S3 object: HTTP {status}"));
        }
        found = true;
    }
    found
        .then_some(())
        .ok_or_else(|| format!("No S3 objects found for {prefix}"))
}

pub async fn delete_prefix(prefix: &str) -> Result<(), String> {
    let config = S3Config::from_env()?;
    let bucket = bucket(&config)?;
    for object in bucket
        .list(format!("{prefix}/"), None)
        .await
        .map_err(|error| error.to_string())?
        .into_iter()
        .flat_map(|page| page.contents)
    {
        let response = bucket
            .delete_object(&object.key)
            .await
            .map_err(|error| error.to_string())?;
        if !(200..300).contains(&response.status_code()) {
            return Err(format!(
                "Unable to delete S3 object: HTTP {}",
                response.status_code()
            ));
        }
    }
    Ok(())
}

pub async fn put_object(key: &str, contents: &[u8]) -> Result<(), String> {
    let config = S3Config::from_env()?;
    let response = bucket(&config)?
        .put_object(key, contents)
        .await
        .map_err(|error| error.to_string())?;
    if (200..300).contains(&response.status_code()) {
        Ok(())
    } else {
        Err(format!(
            "Unable to upload S3 object: HTTP {}",
            response.status_code()
        ))
    }
}

pub async fn get_object(key: &str) -> Result<Vec<u8>, String> {
    let config = S3Config::from_env()?;
    let response = bucket(&config)?
        .get_object(key)
        .await
        .map_err(|error| error.to_string())?;
    if (200..300).contains(&response.status_code()) {
        Ok(response.to_vec())
    } else {
        Err(format!(
            "Unable to download S3 object: HTTP {}",
            response.status_code()
        ))
    }
}

pub async fn delete_object(key: &str) -> Result<(), String> {
    let config = S3Config::from_env()?;
    let response = bucket(&config)?
        .delete_object(key)
        .await
        .map_err(|error| error.to_string())?;
    if (200..300).contains(&response.status_code()) || response.status_code() == 404 {
        Ok(())
    } else {
        Err(format!(
            "Unable to delete S3 object: HTTP {}",
            response.status_code()
        ))
    }
}

fn files_in(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    collect_files(directory, &mut files)?;
    Ok(files)
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in std::fs::read_dir(directory).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.is_dir() {
            collect_files(&path, files)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

#[derive(Debug, Default, Clone, Copy)]
pub struct S3ObjectStore;

impl S3ObjectStore {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ObjectStore for S3ObjectStore {
    async fn get_object(&self, key: &str) -> Result<Vec<u8>, String> {
        get_object(key).await
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<(), String> {
        delete_prefix(prefix).await
    }

    async fn delete(&self, key: &str) -> Result<(), String> {
        delete_object(key).await
    }
}

#[cfg(test)]
mod tests {
    use super::ObjectStore;

    #[test]
    fn object_store_contract_supports_trait_object_injection() {
        fn accepts_store(_: Option<&dyn ObjectStore>) {}
        accepts_store(None);
    }
}
