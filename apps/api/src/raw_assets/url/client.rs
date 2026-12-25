use std::{path::Path, time::Duration};

use futures_util::StreamExt;
use reqwest::{header, Response, Url};
use tokio::{fs::OpenOptions, io::AsyncWriteExt};

use super::{
    model::{parse_source_url, validate_file_name},
    network::DownloadNetwork,
};

const MAX_REDIRECTS: usize = 5;
const TOTAL_DEADLINE: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadError {
    Destination,
    Redirect,
    Network,
    Timeout,
    HttpStatus(u16),
    TooLarge,
    UnsupportedContent,
    Truncated,
    Storage,
    Cancelled,
}

pub struct DownloadedUrl {
    pub file_name: Option<String>,
    pub bytes_downloaded: u64,
}

#[async_trait::async_trait]
pub trait UrlDownloadProgress: Send + Sync {
    async fn report(&self, downloaded: u64, total: Option<u64>) -> Result<(), DownloadError>;
}

#[derive(Default)]
pub struct UrlDownloader {
    network: DownloadNetwork,
}

impl UrlDownloader {
    pub fn from_env() -> Result<Self, String> {
        Ok(Self {
            network: DownloadNetwork::from_env()?,
        })
    }
}

#[async_trait::async_trait]
pub trait UrlDownload: Send + Sync {
    async fn download(
        &self,
        url: &Url,
        target: &Path,
        max_bytes: u64,
        progress: &dyn UrlDownloadProgress,
    ) -> Result<DownloadedUrl, DownloadError>;
}

#[async_trait::async_trait]
impl UrlDownload for UrlDownloader {
    async fn download(
        &self,
        url: &Url,
        target: &Path,
        max_bytes: u64,
        progress: &dyn UrlDownloadProgress,
    ) -> Result<DownloadedUrl, DownloadError> {
        save_download(fetch(&self.network, url), target, max_bytes, progress).await
    }
}

async fn save_download(
    fetch_response: impl std::future::Future<Output = Result<(Response, Url), DownloadError>>,
    target: &Path,
    max_bytes: u64,
    progress: &dyn UrlDownloadProgress,
) -> Result<DownloadedUrl, DownloadError> {
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(target)
        .await
        .map_err(|_| DownloadError::Storage)?;
    let result = tokio::time::timeout(TOTAL_DEADLINE, async {
        let (response, final_url) = fetch_response.await?;
        download_to(response, &final_url, &mut file, max_bytes, progress).await
    })
    .await
    .unwrap_or(Err(DownloadError::Timeout));
    drop(file);
    if result.is_err() {
        let _ = tokio::fs::remove_file(target).await;
    }
    result
}

async fn download_to(
    response: Response,
    final_url: &Url,
    file: &mut tokio::fs::File,
    max_bytes: u64,
    progress: &dyn UrlDownloadProgress,
) -> Result<DownloadedUrl, DownloadError> {
    if response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            let kind = value.split(';').next().unwrap_or_default().trim();
            kind.eq_ignore_ascii_case("text/html")
                || kind.eq_ignore_ascii_case("application/xhtml+xml")
        })
    {
        return Err(DownloadError::UnsupportedContent);
    }
    let total = response.content_length();
    check_download_size(0, total, max_bytes)?;
    let file_name = response_file_name(&response, final_url);
    let mut stream = response.bytes_stream();
    let mut bytes_downloaded = 0_u64;
    let mut last_report = tokio::time::Instant::now();
    progress.report(0, total).await?;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(request_error)?;
        bytes_downloaded = bytes_downloaded.saturating_add(chunk.len() as u64);
        check_download_size(bytes_downloaded, total, max_bytes)?;
        file.write_all(&chunk)
            .await
            .map_err(|_| DownloadError::Storage)?;
        if last_report.elapsed() >= Duration::from_secs(1) {
            progress.report(bytes_downloaded, total).await?;
            last_report = tokio::time::Instant::now();
        }
    }
    if total.is_some_and(|expected| expected != bytes_downloaded) {
        return Err(DownloadError::Truncated);
    }
    file.flush().await.map_err(|_| DownloadError::Storage)?;
    progress.report(bytes_downloaded, total).await?;
    Ok(DownloadedUrl {
        file_name,
        bytes_downloaded,
    })
}

fn check_download_size(bytes: u64, total: Option<u64>, limit: u64) -> Result<(), DownloadError> {
    if bytes > limit || total.is_some_and(|size| size > limit) {
        return Err(DownloadError::TooLarge);
    }
    Ok(())
}

async fn fetch(network: &DownloadNetwork, url: &Url) -> Result<(Response, Url), DownloadError> {
    let mut current = parse_source_url(url.as_str()).map_err(|_| DownloadError::Destination)?;
    for redirects in 0..=MAX_REDIRECTS {
        let client = network.client_for_destination(&current).await?;
        let response = client
            .get(current.clone())
            .send()
            .await
            .map_err(request_error)?;
        if matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            if redirects == MAX_REDIRECTS {
                return Err(DownloadError::Redirect);
            }
            let location = response
                .headers()
                .get(header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or(DownloadError::Redirect)?;
            let target = current
                .join(location)
                .map_err(|_| DownloadError::Redirect)?;
            current = redirect_destination(&current, &target)?;
        } else if response.status() == reqwest::StatusCode::OK {
            return Ok((response, current));
        } else {
            return Err(DownloadError::HttpStatus(response.status().as_u16()));
        }
    }
    Err(DownloadError::Redirect)
}

fn redirect_destination(current: &Url, target: &Url) -> Result<Url, DownloadError> {
    let target = parse_source_url(target.as_str()).map_err(|_| DownloadError::Destination)?;
    if current.scheme() == "https" && target.scheme() != "https" {
        return Err(DownloadError::Destination);
    }
    Ok(target)
}

fn request_error(error: reqwest::Error) -> DownloadError {
    if error.is_timeout() {
        DownloadError::Timeout
    } else {
        DownloadError::Network
    }
}

fn response_file_name(response: &Response, url: &Url) -> Option<String> {
    let attachment_name = response
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| {
            value
                .split(';')
                .skip(1)
                .filter_map(|part| part.trim().split_once('='))
                .find(|(name, _)| name.trim().eq_ignore_ascii_case("filename"))
        })
        .map(|(_, value)| value.trim().trim_matches('"'));
    attachment_name
        .and_then(|name| validate_file_name(name).ok())
        .or_else(|| {
            url.path_segments()?
                .next_back()
                .and_then(|name| validate_file_name(name).ok())
        })
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    type Updates = Vec<(u64, Option<u64>)>;

    #[derive(Default)]
    struct Progress(std::sync::Mutex<Updates>);

    #[async_trait::async_trait]
    impl UrlDownloadProgress for Progress {
        async fn report(&self, bytes: u64, total: Option<u64>) -> Result<(), DownloadError> {
            self.0.lock().unwrap().push((bytes, total));
            Ok(())
        }
    }

    fn response() -> Result<(Response, Url), DownloadError> {
        let stream =
            futures_util::stream::iter([Ok::<_, std::io::Error>(&b"id\n"[..]), Ok(&b"42\n"[..])]);
        let response = axum::http::Response::builder()
            .header(
                header::CONTENT_DISPOSITION,
                "attachment; filename=fixture.csv",
            )
            .body(reqwest::Body::wrap_stream(stream))
            .unwrap()
            .into();
        Ok((
            response,
            Url::parse("https://example.com/download").unwrap(),
        ))
    }

    #[tokio::test]
    async fn saves_unknown_length_response_and_cleans_oversized_partial_file() {
        let target = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let progress = Progress::default();
        let saved = save_download(std::future::ready(response()), &target, 6, &progress)
            .await
            .unwrap();
        assert_eq!(saved.file_name.as_deref(), Some("fixture.csv"));
        assert_eq!(saved.bytes_downloaded, 6);
        assert_eq!(*progress.0.lock().unwrap(), vec![(0, None), (6, None)]);
        assert_eq!(tokio::fs::read(&target).await.unwrap(), b"id\n42\n");
        tokio::fs::remove_file(&target).await.unwrap();
        let error = save_download(
            std::future::ready(response()),
            &target,
            4,
            &Progress::default(),
        )
        .await
        .err()
        .unwrap();
        assert_eq!(error, DownloadError::TooLarge);
        assert!(!target.exists());
    }

    #[tokio::test]
    #[ignore = "requires an explicitly approved HTTPS CSV fixture and configured trusted proxy"]
    async fn streams_csv_through_configured_proxy() {
        let url = parse_source_url(&std::env::var("URL_IMPORT_PROXY_TEST_URL").unwrap()).unwrap();
        let downloader = UrlDownloader::from_env().unwrap();
        assert!(matches!(
            downloader.network,
            DownloadNetwork::TrustedProxy { .. }
        ));
        let target = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let result = downloader
            .download(&url, &target, 1024 * 1024, &Progress::default())
            .await
            .unwrap();
        let actual = tokio::fs::read(&target).await.unwrap();
        tokio::fs::remove_file(&target).await.unwrap();
        assert!(!actual.is_empty());
        assert_eq!(result.bytes_downloaded, actual.len() as u64);
        assert!(result.file_name.unwrap().ends_with(".csv"));
    }

    #[test]
    fn blocks_downgrade_and_applies_limits_without_length_header() {
        let https = Url::parse("https://example.com/data.csv").unwrap();
        let http = Url::parse("http://example.com/data.csv").unwrap();
        assert_eq!(
            redirect_destination(&https, &http),
            Err(DownloadError::Destination)
        );
        assert!(redirect_destination(&http, &https).is_ok());
        assert_eq!(
            check_download_size(11, None, 10),
            Err(DownloadError::TooLarge)
        );
        assert_eq!(
            check_download_size(0, Some(11), 10),
            Err(DownloadError::TooLarge)
        );
        assert!(check_download_size(10, None, 10).is_ok());
    }
}
