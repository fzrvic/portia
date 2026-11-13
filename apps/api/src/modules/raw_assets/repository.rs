use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::modules::jobs::ImportProgress;
use crate::shared::storage::local_raw as raw;

use super::model::{
    GoogleDriveImportJob, ImportProvider, KaggleImportJob, RawAsset, RawAssetFormat,
    RawAssetName, RawFile,
};

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait RawRepository: Send + Sync {
    async fn has_source_key(&self, workspace_id: Uuid, source_key: &str) -> Result<bool, String>;
    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, String>;
    async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFile>, String>;
    async fn find_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAsset>, String>;
    async fn get_raw_files_by_ids(
        &self,
        workspace_id: Uuid,
        file_ids: &[Uuid],
    ) -> Result<Vec<RawFile>, String>;
    #[allow(clippy::too_many_arguments)]
    async fn create_raw_asset(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        source_type: &str,
        original_path: String,
        metadata: serde_json::Value,
        files: Vec<(String, String, i64)>,
    ) -> Result<RawAsset, String>;
    async fn delete_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait RawStorageManager: Send + Sync {
    fn asset_dir(&self, asset_id: Uuid) -> PathBuf;
    fn original_path(&self, asset_id: Uuid, file_name: &str) -> Result<PathBuf, String>;
    fn max_upload_bytes(&self) -> usize;
    async fn unpack_or_copy(&self, asset_id: Uuid, original: &Path) -> Result<(), String>;
    async fn is_archive(&self, original: &Path) -> Result<bool, String>;
    async fn discover_files(&self, asset_id: Uuid) -> Result<Vec<(String, String, i64)>, String>;
    async fn hydrate_asset(&self, asset_id: Uuid) -> Result<(), String>;
    async fn upload_asset(&self, asset_id: Uuid) -> Result<(), String>;
    async fn delete_asset(&self, asset_id: Uuid) -> Result<(), String>;
    async fn remove_asset_dir(&self, asset_id: Uuid) -> Result<(), String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait RawJobRepository: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    async fn create_kaggle_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        dataset_ref: &str,
        file_name: &str,
        display_name: &str,
        description: Option<&str>,
        source_metadata: serde_json::Value,
        max_bytes: i64,
    ) -> Result<KaggleImportJob, String>;
    async fn get_kaggle_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<KaggleImportJob>, String>;
    async fn fail_kaggle_import_job(&self, job_id: Uuid, error: &str) -> Result<(), String>;
    async fn start_kaggle_import_job(&self, job_id: Uuid) -> Result<Option<KaggleImportJob>, String>;
    async fn update_kaggle_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), String>;
    async fn complete_kaggle_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), String>;
    async fn get_imported_file_count(&self, job_id: Uuid) -> Result<Option<(Uuid, usize)>, String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait KaggleImporter: Send + Sync {
    async fn download(
        &self,
        dataset_ref: &str,
        file_name: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait GoogleDriveJobRepository: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    async fn create_google_drive_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        file_id: &str,
        file_name: &str,
        display_name: &str,
        description: Option<&str>,
        source_metadata: serde_json::Value,
        max_bytes: i64,
    ) -> Result<GoogleDriveImportJob, String>;
    async fn get_google_drive_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJob>, String>;
    async fn fail_google_drive_import_job(&self, job_id: Uuid, error: &str) -> Result<(), String>;
    async fn start_google_drive_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJob>, String>;
    async fn update_google_drive_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), String>;
    async fn complete_google_drive_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), String>;
    async fn get_imported_file_count(&self, job_id: Uuid) -> Result<Option<(Uuid, usize)>, String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait GoogleDriveImporter: Send + Sync {
    async fn download(
        &self,
        file_id: &str,
        target: &Path,
        max_bytes: u64,
        progress: &dyn ImportProgress,
    ) -> Result<(), String>;
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct RawAssetRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    #[allow(dead_code)]
    pub description: Option<String>,
    pub source_type: String,
    pub original_path: String,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl RawAssetRow {
    pub fn to_domain(self, files: Vec<RawFile>) -> Result<RawAsset, String> {
        let name = RawAssetName::new(&self.name)?;
        let format = RawAssetFormat::from_path(Path::new(&self.original_path))
            .unwrap_or(RawAssetFormat::Csv);
        let provider = match self.source_type.to_ascii_uppercase().as_str() {
            "KAGGLE" => ImportProvider::Kaggle {
                dataset_ref: self
                    .metadata
                    .get("dataset_ref")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                file_name: Some(self.name.clone()),
                source_metadata: self.metadata.clone(),
            },
            "GOOGLE_DRIVE" => ImportProvider::GoogleDrive {
                file_id: self
                    .metadata
                    .get("file_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                file_name: Some(self.name.clone()),
                source_metadata: self.metadata.clone(),
            },
            _ => ImportProvider::DirectUpload {
                file_name: self.name.clone(),
            },
        };
        let total_size: i64 = files.iter().map(|f| f.file_size_bytes).sum();

        RawAsset::new(
            self.id,
            self.workspace_id,
            name,
            &self.original_path,
            total_size,
            format,
            provider,
            files,
            self.created_at,
        )
    }
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct RawFileRow {
    pub id: Uuid,
    pub raw_asset_id: Uuid,
    pub relative_path: String,
    #[allow(dead_code)]
    pub format: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

impl RawFileRow {
    pub fn to_domain(self) -> Result<RawFile, String> {
        RawFile::new(
            self.id,
            self.raw_asset_id,
            &self.relative_path,
            &self.relative_path,
            self.size_bytes,
            None,
            self.created_at,
        )
    }
}

#[derive(Clone)]
pub struct PostgresRawRepository {
    pool: PgPool,
}

impl PostgresRawRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl RawRepository for PostgresRawRepository {
    async fn has_source_key(&self, workspace_id: Uuid, source_key: &str) -> Result<bool, String> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM raw_assets WHERE workspace_id = $1 AND metadata->>'source_key' = $2)",
        )
        .bind(workspace_id)
        .bind(source_key)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, String> {
        let rows = sqlx::query_as::<_, RawAssetRow>(
            "SELECT * FROM raw_assets WHERE workspace_id = $1 ORDER BY created_at DESC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        rows.into_iter().map(|r| r.to_domain(vec![])).collect()
    }

    async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFile>, String> {
        let rows = sqlx::query_as::<_, RawFileRow>(
            "SELECT * FROM raw_files WHERE raw_asset_id = $1 ORDER BY relative_path",
        )
        .bind(asset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        rows.into_iter().map(RawFileRow::to_domain).collect()
    }

    async fn find_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAsset>, String> {
        let row = sqlx::query_as::<_, RawAssetRow>(
            "SELECT * FROM raw_assets WHERE id = $1 AND workspace_id = $2",
        )
        .bind(asset_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        match row {
            Some(r) => {
                let files = self.list_files(asset_id).await?;
                r.to_domain(files).map(Some)
            }
            None => Ok(None),
        }
    }

    async fn get_raw_files_by_ids(
        &self,
        workspace_id: Uuid,
        file_ids: &[Uuid],
    ) -> Result<Vec<RawFile>, String> {
        let rows = sqlx::query_as::<_, RawFileRow>(
            "SELECT rf.* FROM raw_files rf JOIN raw_assets ra ON ra.id = rf.raw_asset_id WHERE ra.workspace_id = $1 AND rf.id = ANY($2)",
        )
        .bind(workspace_id)
        .bind(file_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        rows.into_iter().map(RawFileRow::to_domain).collect()
    }

    async fn create_raw_asset(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        source_type: &str,
        original_path: String,
        metadata: serde_json::Value,
        files: Vec<(String, String, i64)>,
    ) -> Result<RawAsset, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row = sqlx::query_as::<_, RawAssetRow>(
            "INSERT INTO raw_assets (id, workspace_id, name, description, source_type, original_path, metadata) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(name)
        .bind(description)
        .bind(source_type)
        .bind(original_path)
        .bind(metadata)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let mut domain_files = Vec::new();
        for (relative_path, format, size_bytes) in files {
            let file_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO raw_files (id, raw_asset_id, relative_path, format, size_bytes) VALUES ($1, $2, $3, $4, $5)"
            )
            .bind(file_id)
            .bind(id)
            .bind(&relative_path)
            .bind(&format)
            .bind(size_bytes)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

            domain_files.push(RawFile::new(
                file_id,
                id,
                &relative_path,
                &relative_path,
                size_bytes,
                None,
                Utc::now(),
            )?);
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        row.to_domain(domain_files)
    }

    async fn delete_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;

        sqlx::query(
            "DELETE FROM raw_files WHERE raw_asset_id = $1 AND EXISTS(SELECT 1 FROM raw_assets WHERE id = $1 AND workspace_id = $2)",
        )
        .bind(asset_id)
        .bind(workspace_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        sqlx::query("DELETE FROM raw_assets WHERE id = $1 AND workspace_id = $2")
            .bind(asset_id)
            .bind(workspace_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        tx.commit().await.map_err(|e| e.to_string())?;

        Ok(Ok(()))
    }
}

#[derive(Clone)]
pub struct PostgresRawJobRepository {
    pool: PgPool,
}

impl PostgresRawJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl RawJobRepository for PostgresRawJobRepository {
    async fn create_kaggle_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        dataset_ref: &str,
        file_name: &str,
        display_name: &str,
        description: Option<&str>,
        source_metadata: serde_json::Value,
        max_bytes: i64,
    ) -> Result<KaggleImportJob, String> {
        sqlx::query_as::<_, KaggleImportJob>(
            "INSERT INTO dataset_import_jobs (id, workspace_id, status, dataset_ref, file_name, display_name, description, source_metadata, max_bytes, terms_acknowledged_at) VALUES ($1, $2, 'QUEUED', $3, $4, $5, $6, $7, $8, NOW()) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(dataset_ref)
        .bind(file_name)
        .bind(display_name)
        .bind(description)
        .bind(&source_metadata)
        .bind(max_bytes)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn get_kaggle_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<KaggleImportJob>, String> {
        sqlx::query_as::<_, KaggleImportJob>(
            "SELECT * FROM dataset_import_jobs WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn fail_kaggle_import_job(&self, job_id: Uuid, error: &str) -> Result<(), String> {
        sqlx::query("UPDATE dataset_import_jobs SET status='FAILED', error_message=$2, completed_at=NOW() WHERE id=$1")
            .bind(job_id)
            .bind(error)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn start_kaggle_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<KaggleImportJob>, String> {
        sqlx::query_as::<_, KaggleImportJob>(
            "UPDATE dataset_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), completed_at = NULL, error_message = NULL, bytes_downloaded = 0 WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn update_kaggle_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), String> {
        sqlx::query("UPDATE dataset_import_jobs SET bytes_downloaded = $2 WHERE id = $1")
            .bind(job_id)
            .bind(bytes_downloaded)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn complete_kaggle_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE dataset_import_jobs SET status = 'COMPLETED', raw_asset_id = $2, source_metadata = $3, completed_at = NOW(), error_message = NULL WHERE id = $1"
        )
        .bind(job_id)
        .bind(raw_asset_id)
        .bind(source_metadata)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn get_imported_file_count(&self, job_id: Uuid) -> Result<Option<(Uuid, usize)>, String> {
        let result: Option<(Uuid, i64)> = sqlx::query_as(
            "SELECT dij.raw_asset_id, COUNT(rf.id) FROM dataset_import_jobs dij JOIN raw_files rf ON rf.raw_asset_id = dij.raw_asset_id WHERE dij.id = $1 GROUP BY dij.raw_asset_id",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(result.map(|(raw_asset_id, count)| (raw_asset_id, count as usize)))
    }
}

#[derive(Clone)]
pub struct PostgresGoogleDriveJobRepository {
    pool: PgPool,
}

impl PostgresGoogleDriveJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl GoogleDriveJobRepository for PostgresGoogleDriveJobRepository {
    async fn create_google_drive_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        file_id: &str,
        file_name: &str,
        display_name: &str,
        description: Option<&str>,
        source_metadata: serde_json::Value,
        max_bytes: i64,
    ) -> Result<GoogleDriveImportJob, String> {
        sqlx::query_as::<_, GoogleDriveImportJob>(
            "INSERT INTO google_drive_import_jobs (id, workspace_id, status, file_id, file_name, display_name, description, source_metadata, max_bytes) VALUES ($1, $2, 'QUEUED', $3, $4, $5, $6, $7, $8) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(file_id)
        .bind(file_name)
        .bind(display_name)
        .bind(description)
        .bind(&source_metadata)
        .bind(max_bytes)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn get_google_drive_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJob>, String> {
        sqlx::query_as::<_, GoogleDriveImportJob>(
            "SELECT * FROM google_drive_import_jobs WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn fail_google_drive_import_job(&self, job_id: Uuid, error: &str) -> Result<(), String> {
        sqlx::query("UPDATE google_drive_import_jobs SET status='FAILED', error_message=$2, completed_at=NOW() WHERE id=$1")
            .bind(job_id)
            .bind(error)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn start_google_drive_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJob>, String> {
        sqlx::query_as::<_, GoogleDriveImportJob>(
            "UPDATE google_drive_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), completed_at = NULL, error_message = NULL, bytes_downloaded = 0 WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn update_google_drive_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), String> {
        sqlx::query("UPDATE google_drive_import_jobs SET bytes_downloaded = $2 WHERE id = $1")
            .bind(job_id)
            .bind(bytes_downloaded)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn complete_google_drive_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE google_drive_import_jobs SET status = 'COMPLETED', raw_asset_id = $2, source_metadata = $3, completed_at = NOW(), error_message = NULL WHERE id = $1"
        )
        .bind(job_id)
        .bind(raw_asset_id)
        .bind(source_metadata)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn get_imported_file_count(&self, job_id: Uuid) -> Result<Option<(Uuid, usize)>, String> {
        let result: Option<(Uuid, i64)> = sqlx::query_as(
            "SELECT gdj.raw_asset_id, COUNT(rf.id) FROM google_drive_import_jobs gdj JOIN raw_files rf ON rf.raw_asset_id = gdj.raw_asset_id WHERE gdj.id = $1 GROUP BY gdj.raw_asset_id",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(result.map(|(raw_asset_id, count)| (raw_asset_id, count as usize)))
    }
}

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

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{
        GoogleDriveImporter, GoogleDriveJobRepository, KaggleImporter, RawAssetRow, RawFileRow,
        RawJobRepository, RawRepository, RawStorageManager,
    };

    #[test]
    fn repository_contracts_support_trait_object_injection() {
        fn accepts_repo(_: Option<&dyn RawRepository>) {}
        fn accepts_storage(_: Option<&dyn RawStorageManager>) {}
        fn accepts_kaggle_repo(_: Option<&dyn RawJobRepository>) {}
        fn accepts_kaggle_importer(_: Option<&dyn KaggleImporter>) {}
        fn accepts_drive_repo(_: Option<&dyn GoogleDriveJobRepository>) {}
        fn accepts_drive_importer(_: Option<&dyn GoogleDriveImporter>) {}
        accepts_repo(None);
        accepts_storage(None);
        accepts_kaggle_repo(None);
        accepts_kaggle_importer(None);
        accepts_drive_repo(None);
        accepts_drive_importer(None);
    }

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let asset_row = RawAssetRow {
            id,
            workspace_id,
            name: "test_dataset".to_string(),
            description: None,
            source_type: "UPLOAD".to_string(),
            original_path: "/tmp/test.csv".to_string(),
            metadata: serde_json::json!({}),
            created_at: now,
        };

        let asset = asset_row.to_domain(vec![]).unwrap();
        assert_eq!(asset.id, id);
        assert_eq!(asset.original_file_name.as_str(), "test_dataset");

        let file_row = RawFileRow {
            id,
            raw_asset_id: id,
            relative_path: "data.csv".to_string(),
            format: "csv".to_string(),
            size_bytes: 1024,
            created_at: now,
        };

        let file = file_row.to_domain().unwrap();
        assert_eq!(file.original_file_name, "data.csv");
        assert_eq!(file.file_size_bytes, 1024);
    }
}
