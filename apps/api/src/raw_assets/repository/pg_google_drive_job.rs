use std::sync::Arc;

use super::super::model::GoogleDriveImportJob;
use super::*;
use crate::temporal::{
    commands::GoogleDriveRawImportCommand,
    pg_dispatch::PostgresWorkflowDispatchOutboxRepository,
    routing::{WorkflowRouter, WorkflowRoutingPolicy},
    task_dispatch::WorkflowDispatchEnvelope,
    task_identity::DurableTaskKind,
};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Clone)]
pub struct PostgresGoogleDriveJobRepository {
    pool: PgPool,
    router: Arc<dyn WorkflowRouter>,
}

impl PostgresGoogleDriveJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self::with_router(pool, Arc::new(WorkflowRoutingPolicy::rust_only()))
    }

    pub fn with_router(pool: PgPool, router: Arc<dyn WorkflowRouter>) -> Self {
        Self { pool, router }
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
        let max_bytes_u64 = u64::try_from(max_bytes)
            .map_err(|_| "Google Drive import max_bytes must be non-negative")?;
        let command = GoogleDriveRawImportCommand::new(
            id,
            workspace_id,
            file_id,
            file_name,
            display_name,
            description.map(ToOwned::to_owned),
            source_metadata.clone(),
            max_bytes_u64,
        )?;
        let kind = DurableTaskKind::GoogleDriveRawImport;
        let route = self.router.route(kind, workspace_id);
        let envelope = WorkflowDispatchEnvelope::from_command_for_route(
            kind,
            id,
            workspace_id,
            kind.format_workflow_id(id),
            route,
            &command,
        )?;

        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let inserted = sqlx::query_as::<_, GoogleDriveImportJob>(
            "INSERT INTO google_drive_import_jobs (id, workspace_id, status, file_id, file_name, display_name, description, source_metadata, max_bytes) VALUES ($1, $2, 'QUEUED', $3, $4, $5, $6, $7, $8) ON CONFLICT (id) DO NOTHING RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(file_id)
        .bind(file_name)
        .bind(display_name)
        .bind(description)
        .bind(&source_metadata)
        .bind(max_bytes)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let job = match inserted {
            Some(job) => {
                PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope).await?;
                job
            }
            None => {
                let existing = sqlx::query_as::<_, GoogleDriveImportJob>(
                    "SELECT * FROM google_drive_import_jobs WHERE id = $1 AND workspace_id = $2",
                )
                .bind(id)
                .bind(workspace_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(|| {
                    "Google Drive import job ID conflicts with another workspace".to_string()
                })?;
                if !PostgresWorkflowDispatchOutboxRepository::exists_for_task_conn(
                    &mut tx, kind, id,
                )
                .await?
                {
                    PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope)
                        .await?;
                }
                existing
            }
        };

        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(job)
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
