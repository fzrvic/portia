use crate::repositories::DatasetImportJob;
use sqlx::PgPool;
use uuid::Uuid;

#[async_trait::async_trait]
pub trait RawJobRepository: Send + Sync {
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
    ) -> Result<DatasetImportJob, sqlx::Error>;
    async fn get_kaggle_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetImportJob>, sqlx::Error>;
    async fn fail_kaggle_import_job(&self, job_id: Uuid, error: &str) -> Result<(), sqlx::Error>;
    async fn start_kaggle_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetImportJob>, sqlx::Error>;
    async fn update_kaggle_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), sqlx::Error>;
    async fn complete_kaggle_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), sqlx::Error>;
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
    ) -> Result<DatasetImportJob, sqlx::Error> {
        sqlx::query_as::<_, DatasetImportJob>(
            "INSERT INTO dataset_import_jobs (id, workspace_id, status, dataset_ref, file_name, display_name, description, source_metadata, max_bytes, terms_acknowledged_at) VALUES ($1, $2, 'QUEUED', $3, $4, $5, $6, $7, $8, NOW()) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(dataset_ref)
        .bind(file_name)
        .bind(display_name)
        .bind(description)
        .bind(source_metadata)
        .bind(max_bytes)
        .fetch_one(&self.pool)
        .await
    }

    async fn get_kaggle_import_job(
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

    async fn fail_kaggle_import_job(&self, job_id: Uuid, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE dataset_import_jobs SET status='FAILED', error_message=$2, completed_at=NOW() WHERE id=$1")
            .bind(job_id)
            .bind(error)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn start_kaggle_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetImportJob>, sqlx::Error> {
        sqlx::query_as::<_, DatasetImportJob>(
            "UPDATE dataset_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), completed_at = NULL, error_message = NULL, bytes_downloaded = 0 WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn update_kaggle_import_progress(
        &self,
        job_id: Uuid,
        bytes_downloaded: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE dataset_import_jobs SET bytes_downloaded = $2 WHERE id = $1")
            .bind(job_id)
            .bind(bytes_downloaded)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn complete_kaggle_import_job(
        &self,
        job_id: Uuid,
        raw_asset_id: Uuid,
        source_metadata: serde_json::Value,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE dataset_import_jobs SET status = 'COMPLETED', raw_asset_id = $2, source_metadata = $3, completed_at = NOW(), error_message = NULL WHERE id = $1"
        )
        .bind(job_id)
        .bind(raw_asset_id)
        .bind(source_metadata)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
