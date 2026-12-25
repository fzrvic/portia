use chrono::{DateTime, Utc};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::raw_assets::{safe_file_name, RawAssetFormat, RawAssetName};

pub const MAX_URL_LENGTH: usize = 8192;
pub const DEFAULT_MAX_BYTES: i64 = 1024 * 1024 * 1024;

#[derive(Deserialize)]
pub struct UrlImportRequest {
    pub url: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub file_name: Option<String>,
}

pub struct NewUrlImport {
    pub identity: UrlImportIdentity,
    pub execution_url: Url,
    pub source_host: String,
    pub requested_name: Option<String>,
    pub description: Option<String>,
    pub file_name: Option<String>,
    pub max_bytes: i64,
}

impl NewUrlImport {
    pub fn new(
        workspace_id: Uuid,
        request: UrlImportRequest,
        max_bytes: i64,
    ) -> Result<Self, String> {
        let execution_url = parse_source_url(&request.url)?;
        let source_host = execution_url
            .host_str()
            .ok_or("URL must have a host")?
            .to_owned();
        let requested_name = request
            .name
            .as_deref()
            .map(RawAssetName::new)
            .transpose()?
            .map(|name| name.into_inner());
        if request
            .description
            .as_ref()
            .is_some_and(|value| value.len() > 4096)
        {
            return Err("Description is too long".into());
        }
        let file_name = request
            .file_name
            .map(|name| validate_file_name(&name).map(str::to_owned))
            .transpose()?;

        Ok(Self {
            identity: UrlImportIdentity {
                workspace_id,
                job_id: Uuid::new_v4(),
            },
            execution_url,
            source_host,
            requested_name,
            description: request.description,
            file_name,
            max_bytes,
        })
    }
}

pub fn parse_source_url(input: &str) -> Result<Url, String> {
    let input = input.trim();
    if input.len() > MAX_URL_LENGTH || input.chars().any(char::is_control) {
        return Err("Invalid or too long URL".into());
    }
    let Some((_, remainder)) = input.split_once("://") else {
        return Err("Enter an absolute HTTP or HTTPS URL".into());
    };
    let authority = remainder.split(['/', '?', '#']).next().unwrap_or_default();
    let mut url = Url::parse(input).map_err(|_| "Invalid URL")?;
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err("Enter an absolute HTTP or HTTPS URL".into());
    }
    if authority.contains('@') || !url.username().is_empty() || url.password().is_some() {
        return Err("URL credentials are unsupported".into());
    }
    if url.port().is_some() {
        return Err("Use the standard port for HTTP or HTTPS".into());
    }
    url.set_fragment(None);
    Ok(url)
}

pub fn validate_file_name(name: &str) -> Result<&str, String> {
    if name.len() > 255 || name.chars().any(char::is_control) {
        return Err("Invalid file name".into());
    }
    let name = safe_file_name(name)?;
    let format = RawAssetFormat::from_path(std::path::Path::new(name));
    format.ok_or("Use a supported file extension")?;
    Ok(name)
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct UrlImportIdentity {
    pub workspace_id: Uuid,
    pub job_id: Uuid,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum UrlImportStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct UrlImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_asset_id: Option<Uuid>,
    pub source_host: String,
    pub display_name: String,
    pub file_name: Option<String>,
    pub status: UrlImportStatus,
    pub bytes_downloaded: i64,
    pub max_bytes: i64,
    pub total_bytes: Option<i64>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_validation_preserves_query_but_drops_fragment() {
        let url = parse_source_url(" https://example.com:443/data.csv?type=csv#page ").unwrap();
        assert_eq!(url.as_str(), "https://example.com/data.csv?type=csv");
        assert!(parse_source_url("https://example.com:8443/data.csv").is_err());
        assert!(parse_source_url("https://user@example.com/data.csv").is_err());
        assert!(parse_source_url("file:///data.csv").is_err());
        assert!(parse_source_url("https://example.com/\ndata.csv").is_err());
    }

    #[test]
    fn filename_override_must_be_a_single_supported_filename() {
        assert_eq!(validate_file_name("data.ndjson").unwrap(), "data.ndjson");
        assert!(validate_file_name("../data.csv").is_err());
        assert!(validate_file_name("index.html").is_err());
        assert!(validate_file_name("data\x00.csv").is_err());
    }
}
