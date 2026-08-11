use sqlx::PgPool;
use uuid::Uuid;
use crate::repositories::GoogleDriveImportJob;

#[async_trait::async_trait]
pub trait GoogleDriveJobRepository: Send + Sync {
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
    ) -> Result<GoogleDriveImportJob, sqlx::Error>;
    
    async fn get_google_drive_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJob>, sqlx::Error>;
    
    async fn fail_google_drive_import_job(
        &self,
        job_id: Uuid,
        error: &str,
    ) -> Result<(), sqlx::Error>;
    
    async fn start_google_drive_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJob>, sqlx::Error>;
    
    async fn update_google_drive_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), sqlx::Error>;
    
    async fn complete_google_drive_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), sqlx::Error>;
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
    ) -> Result<GoogleDriveImportJob, sqlx::Error> {
        sqlx::query_as::<_, GoogleDriveImportJob>(
            "INSERT INTO google_drive_import_jobs (id, workspace_id, status, file_id, file_name, display_name, description, source_metadata, max_bytes) VALUES ($1, $2, 'QUEUED', $3, $4, $5, $6, $7, $8) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(file_id)
        .bind(file_name)
        .bind(display_name)
        .bind(description)
        .bind(source_metadata)
        .bind(max_bytes)
        .fetch_one(&self.pool)
        .await
    }

    async fn get_google_drive_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJob>, sqlx::Error> {
        sqlx::query_as::<_, GoogleDriveImportJob>(
            "SELECT * FROM google_drive_import_jobs WHERE id = $1 AND workspace_id = $2"
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn fail_google_drive_import_job(
        &self,
        job_id: Uuid,
        error: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE google_drive_import_jobs SET status='FAILED', error_message=$2, completed_at=NOW() WHERE id=$1")
            .bind(job_id)
            .bind(error)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn start_google_drive_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJob>, sqlx::Error> {
        sqlx::query_as::<_, GoogleDriveImportJob>(
            "UPDATE google_drive_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), completed_at = NULL, error_message = NULL, bytes_downloaded = 0 WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn update_google_drive_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE google_drive_import_jobs SET bytes_downloaded = $2 WHERE id = $1")
            .bind(job_id)
            .bind(bytes_downloaded)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn complete_google_drive_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE google_drive_import_jobs SET status = 'COMPLETED', raw_asset_id = $2, source_metadata = $3, completed_at = NOW(), error_message = NULL WHERE id = $1"
        )
        .bind(job_id)
        .bind(raw_asset_id)
        .bind(source_metadata)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
