//! Progress reporting contract for data imports.

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait ImportProgress: Send + Sync {
    async fn report(&self, bytes_downloaded: i64) -> Result<(), String>;
}
