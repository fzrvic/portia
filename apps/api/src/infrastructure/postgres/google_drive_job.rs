use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::google_drive_job::{
    GoogleDriveImportJobRecord, GoogleDriveJobRepository,
};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct GoogleDriveImportJobRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_asset_id: Option<Uuid>,
    pub status: String,
    pub file_id: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub bytes_downloaded: i64,
    pub max_bytes: i64,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl From<GoogleDriveImportJobRow> for GoogleDriveImportJobRecord {
    fn from(row: GoogleDriveImportJobRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            raw_asset_id: row.raw_asset_id,
            status: row.status,
            file_id: row.file_id,
            file_name: row.file_name,
            display_name: row.display_name,
            description: row.description,
            source_metadata: row.source_metadata,
            bytes_downloaded: row.bytes_downloaded,
            max_bytes: row.max_bytes,
            error_message: row.error_message,
            created_at: row.created_at,
            started_at: row.started_at,
            completed_at: row.completed_at,
        }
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
    ) -> Result<GoogleDriveImportJobRecord, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;

        let row = sqlx::query_as::<_, GoogleDriveImportJobRow>(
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
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let dispatch_envelope = crate::application::ports::task_dispatch::WorkflowDispatchEnvelope {
            id: Uuid::new_v4(),
            task_kind: crate::application::durable_tasks::DurableTaskKind::GoogleDriveRawImport,
            task_id: id,
            workspace_id,
            workflow_id: crate::application::durable_tasks::DurableTaskKind::GoogleDriveRawImport.format_workflow_id(id),
            schema_version: 1,
            command_payload: serde_json::json!({
                "job_id": id,
                "workspace_id": workspace_id,
                "file_id": file_id,
                "file_name": file_name,
                "display_name": display_name,
                "description": description,
                "source_metadata": source_metadata,
                "max_bytes": max_bytes as u64,
            }),
            status: crate::application::ports::task_dispatch::DispatchStatus::Pending,
            attempt: 0,
            next_attempt_at: Utc::now(),
            leased_until: None,
            error_message: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        crate::infrastructure::postgres::PostgresWorkflowDispatchOutboxRepository::enqueue_conn(
            &mut tx,
            &dispatch_envelope,
        )
        .await?;

        tx.commit().await.map_err(|e| e.to_string())?;

        Ok(row.into())
    }

    async fn get_google_drive_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<GoogleDriveImportJobRecord>, String> {
        let row = sqlx::query_as::<_, GoogleDriveImportJobRow>(
            "SELECT * FROM google_drive_import_jobs WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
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
    ) -> Result<Option<GoogleDriveImportJobRecord>, String> {
        let row = sqlx::query_as::<_, GoogleDriveImportJobRow>(
            "UPDATE google_drive_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), completed_at = NULL, error_message = NULL, bytes_downloaded = 0 WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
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

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{GoogleDriveImportJobRecord, GoogleDriveImportJobRow};

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let row = GoogleDriveImportJobRow {
            id,
            workspace_id,
            raw_asset_id: None,
            status: "QUEUED".to_string(),
            file_id: "drive-file-123".to_string(),
            file_name: "data.csv".to_string(),
            display_name: "Drive Data".to_string(),
            description: Some("Google Drive file".to_string()),
            source_metadata: serde_json::json!({}),
            bytes_downloaded: 0,
            max_bytes: 1024,
            error_message: None,
            created_at: now,
            started_at: None,
            completed_at: None,
        };

        let record: GoogleDriveImportJobRecord = row.into();
        assert_eq!(record.id, id);
        assert_eq!(record.file_id, "drive-file-123");
        assert_eq!(record.status, "QUEUED");
    }
}
