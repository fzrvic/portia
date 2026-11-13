use super::storage::RawStorageManager;
use crate::shared::storage::local_raw as raw;
use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Default, Clone)]
pub struct LocalAndObjectRawStorage;

impl LocalAndObjectRawStorage {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait::async_trait]
impl RawStorageManager for LocalAndObjectRawStorage {
    fn asset_dir(&self, asset_id: Uuid) -> PathBuf {
        raw::raw_dir(asset_id)
    }

    fn original_path(&self, asset_id: Uuid, file_name: &str) -> Result<PathBuf, String> {
        raw::original_path(asset_id, file_name)
    }

    fn max_upload_bytes(&self) -> usize {
        raw::MAX_UPLOAD_BYTES
    }

    async fn unpack_or_copy(&self, asset_id: Uuid, original: &Path) -> Result<(), String> {
        let orig = original.to_path_buf();
        tokio::task::spawn_blocking(move || raw::unpack_or_copy(asset_id, &orig))
            .await
            .map_err(|e| e.to_string())?
    }

    async fn is_archive(&self, original: &Path) -> Result<bool, String> {
        let original = original.to_path_buf();
        tokio::task::spawn_blocking(move || {
            let mut file = std::fs::File::open(original).map_err(|error| error.to_string())?;
            use std::io::Read;
            let mut signature = [0_u8; 4];
            match file.read_exact(&mut signature) {
                Ok(()) => Ok(matches!(
                    signature,
                    [b'P', b'K', 3, 4] | [b'P', b'K', 5, 6] | [b'P', b'K', 7, 8]
                )),
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
                Err(error) => Err(error.to_string()),
            }
        })
        .await
        .map_err(|error| error.to_string())?
    }

    async fn discover_files(&self, asset_id: Uuid) -> Result<Vec<(String, String, i64)>, String> {
        tokio::task::spawn_blocking(move || raw::discover_raw_files(asset_id))
            .await
            .map_err(|e| e.to_string())?
    }

    async fn hydrate_asset(&self, asset_id: Uuid) -> Result<(), String> {
        raw::hydrate_asset(asset_id).await
    }

    async fn upload_asset(&self, asset_id: Uuid) -> Result<(), String> {
        raw::upload_asset(asset_id).await
    }

    async fn delete_asset(&self, asset_id: Uuid) -> Result<(), String> {
        raw::delete_asset(asset_id).await
    }

    async fn remove_asset_dir(&self, asset_id: Uuid) -> Result<(), String> {
        let dir = raw::raw_dir(asset_id);
        if dir.exists() {
            tokio::fs::remove_dir_all(&dir)
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
