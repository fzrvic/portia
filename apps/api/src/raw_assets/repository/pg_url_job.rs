use std::sync::Arc;

use sqlx::{types::Json, PgPool};

use crate::raw_assets::url::model::{NewUrlImport, UrlImportIdentity, UrlImportJob};
use crate::temporal::{
    pg_dispatch::PostgresWorkflowDispatchOutboxRepository,
    routing::{WorkflowRouter, WorkflowRoutingPolicy},
    task_dispatch::WorkflowDispatchEnvelope,
    task_identity::DurableTaskKind,
};

use super::url_job::{CreateUrlJobError, UrlJobRepository};

// Select public fields explicitly so worker-only data cannot enter a status response.
const PUBLIC_JOB: &str = "id, workspace_id, raw_asset_id, source_host, COALESCE(NULLIF(display_name, ''), source_host) AS display_name,
    file_name, status, bytes_downloaded, max_bytes, total_bytes, error_code, error_message,
    created_at, started_at, completed_at";

#[derive(Clone)]
pub struct PostgresUrlJobRepository {
    pool: PgPool,
    router: Arc<dyn WorkflowRouter>,
}

impl PostgresUrlJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self::with_router(pool, Arc::new(WorkflowRoutingPolicy::rust_only()))
    }

    pub fn with_router(pool: PgPool, router: Arc<dyn WorkflowRouter>) -> Self {
        Self { pool, router }
    }
}

#[async_trait::async_trait]
impl UrlJobRepository for PostgresUrlJobRepository {
    async fn create_with_dispatch(
        &self,
        job: NewUrlImport,
    ) -> Result<UrlImportJob, CreateUrlJobError> {
        let identity = job.identity;
        let kind = DurableTaskKind::UrlRawImport;
        let route = self.router.route(kind, identity.workspace_id);
        let envelope = WorkflowDispatchEnvelope::from_command_for_route(
            kind,
            identity.job_id,
            identity.workspace_id,
            kind.format_workflow_id(identity.job_id),
            route,
            &identity,
        )
        .map_err(|_| CreateUrlJobError::Persistence)?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|_| CreateUrlJobError::Persistence)?;
        let sql = format!("WITH inserted AS (
            INSERT INTO url_import_jobs
                (id, workspace_id, execution_url, source_host, display_name, description, file_name, max_bytes)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (id) DO NOTHING
            RETURNING {PUBLIC_JOB}
        ) SELECT to_jsonb(inserted) FROM inserted");
        let inserted = sqlx::query_scalar::<_, Json<UrlImportJob>>(&sql)
            .bind(identity.job_id)
            .bind(identity.workspace_id)
            .bind(job.execution_url.as_str())
            .bind(job.source_host)
            .bind(job.requested_name.unwrap_or_default())
            .bind(job.description)
            .bind(job.file_name)
            .bind(job.max_bytes)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| {
                if error
                    .as_database_error()
                    .and_then(|error| error.constraint())
                    == Some("url_import_jobs_workspace_id_fkey")
                {
                    CreateUrlJobError::WorkspaceNotFound
                } else {
                    CreateUrlJobError::Persistence
                }
            })?;
        let snapshot = match inserted {
            Some(Json(snapshot)) => {
                PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope)
                    .await
                    .map_err(|_| CreateUrlJobError::Persistence)?;
                snapshot
            }
            None => {
                let existing_sql = format!(
                    "SELECT to_jsonb(snapshot) FROM (
                        SELECT {PUBLIC_JOB} FROM url_import_jobs WHERE workspace_id = $1 AND id = $2
                    ) AS snapshot"
                );
                let Json(existing) = sqlx::query_scalar::<_, Json<UrlImportJob>>(&existing_sql)
                    .bind(identity.workspace_id)
                    .bind(identity.job_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|_| CreateUrlJobError::Persistence)?
                    .ok_or(CreateUrlJobError::Persistence)?;
                if !PostgresWorkflowDispatchOutboxRepository::exists_for_task_conn(
                    &mut tx,
                    kind,
                    identity.job_id,
                )
                .await
                .map_err(|_| CreateUrlJobError::Persistence)?
                {
                    PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope)
                        .await
                        .map_err(|_| CreateUrlJobError::Persistence)?;
                }
                existing
            }
        };
        tx.commit()
            .await
            .map_err(|_| CreateUrlJobError::Persistence)?;
        Ok(snapshot)
    }

    async fn find_url_job(
        &self,
        identity: UrlImportIdentity,
    ) -> Result<Option<UrlImportJob>, String> {
        let sql = format!(
            "SELECT to_jsonb(snapshot) FROM (
            SELECT {PUBLIC_JOB} FROM url_import_jobs WHERE workspace_id = $1 AND id = $2
        ) AS snapshot"
        );
        sqlx::query_scalar::<_, Json<UrlImportJob>>(&sql)
            .bind(identity.workspace_id)
            .bind(identity.job_id)
            .fetch_optional(&self.pool)
            .await
            .map(|job| job.map(|Json(snapshot)| snapshot))
            .map_err(|_| "Could not read URL import job".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw_assets::url::model::{UrlImportRequest, UrlImportStatus, DEFAULT_MAX_BYTES};
    use sqlx::migrate::Migrator;
    use std::borrow::Cow;
    use uuid::Uuid;

    const MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

    async fn workspace(pool: &PgPool) -> Uuid {
        let user_id: Uuid = sqlx::query_scalar(
            "INSERT INTO users (email, name) VALUES ($1, 'URL import test') RETURNING id",
        )
        .bind(format!("{}@example.com", Uuid::new_v4()))
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query_scalar(
            "INSERT INTO workspaces (user_id, name, slug) VALUES ($1, 'Fixture', 'fixture') RETURNING id",
        )
        .bind(user_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    fn fixture(workspace_id: Uuid) -> NewUrlImport {
        NewUrlImport::new(
            workspace_id,
            UrlImportRequest {
                url: "https://example.com/data.csv?fixture=internal-only".into(),
                file_name: None,
                name: None,
                description: None,
            },
            DEFAULT_MAX_BYTES,
        )
        .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "requires PostgreSQL with permission to create an isolated test database"]
    async fn url_job_and_dispatch_are_atomic(pool: PgPool) {
        let workspace_id = workspace(&pool).await;
        let repo = PostgresUrlJobRepository::new(pool.clone());
        let input = fixture(workspace_id);
        let identity = input.identity;
        let job = repo.create_with_dispatch(input).await.unwrap();
        assert_eq!(job.status, UrlImportStatus::Queued);
        assert_eq!(job.workspace_id, workspace_id);

        let (workflow_id, payload): (String, serde_json::Value) = sqlx::query_as(
            "SELECT workflow_id, command_payload FROM workflow_dispatch_outbox WHERE task_id = $1",
        )
        .bind(identity.job_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(workflow_id, format!("url-import-{}", identity.job_id));
        assert_eq!(payload, serde_json::to_value(identity).unwrap());
        let status = repo.find_url_job(identity).await.unwrap().unwrap();
        assert!(!serde_json::to_string(&status)
            .unwrap()
            .contains("internal-only"));
        let other = UrlImportIdentity {
            workspace_id: workspace(&pool).await,
            ..identity
        };
        assert!(repo.find_url_job(other).await.unwrap().is_none());

        // Force the second write to fail after the URL job insert.
        sqlx::query(
            "ALTER TABLE workflow_dispatch_outbox ADD CONSTRAINT fixture_reject_url
             CHECK (task_kind <> 'url_raw_import') NOT VALID",
        )
        .execute(&pool)
        .await
        .unwrap();
        let rejected = fixture(workspace_id);
        let rejected_identity = rejected.identity;
        assert_eq!(
            repo.create_with_dispatch(rejected).await.unwrap_err(),
            CreateUrlJobError::Persistence,
        );
        assert!(repo
            .find_url_job(rejected_identity)
            .await
            .unwrap()
            .is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "requires PostgreSQL with permission to create an isolated test database"]
    async fn superseded_attempt_cannot_publish_or_fail_the_job(pool: PgPool) {
        let workspace_id = workspace(&pool).await;
        let repo = PostgresUrlJobRepository::new(pool.clone());
        let job = fixture(workspace_id);
        let identity = job.identity;
        repo.create_with_dispatch(job).await.unwrap();
        let first = repo.claim(identity, 1).await.unwrap().unwrap();
        let second = repo.claim(identity, 2).await.unwrap().unwrap();
        let asset = || UrlAssetFiles {
            file_name: "example.csv".into(),
            original_path: "original/example.csv".into(),
            files: vec![("example.csv".into(), "CSV".into(), 12)],
        };

        assert!(!repo
            .publish(identity, first.candidate_id, asset())
            .await
            .unwrap());
        repo.terminate(
            identity,
            "FIXTURE",
            "Superseded attempt",
            false,
            Some(first.candidate_id),
        )
        .await
        .unwrap();
        assert!(!repo
            .progress(identity, first.candidate_id, 2, None)
            .await
            .unwrap());
        assert!(repo
            .publish(identity, second.candidate_id, asset())
            .await
            .unwrap());
        let completed = repo.find_url_job(identity).await.unwrap().unwrap();
        assert_eq!(completed.status, UrlImportStatus::Completed);
        assert_eq!(completed.raw_asset_id, Some(second.candidate_id));
        assert!(repo.claim(identity, 3).await.unwrap().is_none());
        let execution_url: Option<String> =
            sqlx::query_scalar("SELECT execution_url FROM url_import_jobs WHERE id = $1")
                .bind(identity.job_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(execution_url.is_none());
        sqlx::query("UPDATE url_import_candidates SET reclaim_after = now() - interval '1 second'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            repo.expired_candidates().await.unwrap(),
            vec![first.candidate_id]
        );
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "requires PostgreSQL with permission to create an isolated test database"]
    async fn url_import_migration_preserves_existing_workspace(pool: PgPool) {
        let baseline = Migrator {
            migrations: Cow::Owned(
                MIGRATIONS
                    .iter()
                    .filter(|migration| migration.version < 33)
                    .cloned()
                    .collect(),
            ),
            ..Migrator::DEFAULT
        };
        baseline.run(&pool).await.unwrap();
        let workspace_id = workspace(&pool).await;
        MIGRATIONS.run(&pool).await.unwrap();
        let repo = PostgresUrlJobRepository::new(pool);
        assert_eq!(
            repo.create_with_dispatch(fixture(workspace_id))
                .await
                .unwrap()
                .workspace_id,
            workspace_id
        );
    }
}

use super::url_job::{UrlAssetFiles, UrlImportAttempt, UrlImportExecutionRepository};
use super::PostgresRawRepository;
use uuid::Uuid;

fn worker_db_error(_: sqlx::Error) -> String {
    "Could not update URL import job".to_string()
}

#[async_trait::async_trait]
impl UrlImportExecutionRepository for PostgresUrlJobRepository {
    async fn claim(
        &self,
        identity: UrlImportIdentity,
        attempt: u32,
    ) -> Result<Option<UrlImportAttempt>, String> {
        let candidate_id = Uuid::new_v4();
        let mut tx = self.pool.begin().await.map_err(worker_db_error)?;
        let input = sqlx::query_as::<_, (String, Option<String>, i64)>(
            "UPDATE url_import_jobs SET status = 'RUNNING', active_attempt_id = $3,
                started_at = COALESCE(started_at, now()), attempt_number = $4,
                bytes_downloaded = 0, total_bytes = NULL
             WHERE workspace_id = $1 AND id = $2 AND attempt_number < $4
               AND status IN ('QUEUED', 'RUNNING')
             RETURNING execution_url, file_name, max_bytes",
        )
        .bind(identity.workspace_id)
        .bind(identity.job_id)
        .bind(candidate_id)
        .bind(i32::try_from(attempt).map_err(|_| "Invalid activity attempt")?)
        .fetch_optional(&mut *tx)
        .await
        .map_err(worker_db_error)?;
        let Some((execution_url, file_name, max_bytes)) = input else {
            return Ok(None);
        };
        sqlx::query(
            "INSERT INTO url_import_candidates (id, job_id, reclaim_after)
             VALUES ($1, $2, now() + interval '3 hours')",
        )
        .bind(candidate_id)
        .bind(identity.job_id)
        .execute(&mut *tx)
        .await
        .map_err(worker_db_error)?;
        tx.commit().await.map_err(worker_db_error)?;
        Ok(Some(UrlImportAttempt {
            candidate_id,
            execution_url,
            file_name,
            max_bytes,
        }))
    }

    async fn progress(
        &self,
        identity: UrlImportIdentity,
        candidate_id: Uuid,
        bytes: i64,
        total: Option<i64>,
    ) -> Result<bool, String> {
        let result = sqlx::query(
            "UPDATE url_import_jobs SET bytes_downloaded = $4, total_bytes = COALESCE($5, total_bytes)
             WHERE workspace_id = $1 AND id = $2 AND active_attempt_id = $3 AND status = 'RUNNING'",
        )
        .bind(identity.workspace_id).bind(identity.job_id).bind(candidate_id).bind(bytes).bind(total)
        .execute(&self.pool).await.map_err(worker_db_error)?;
        Ok(result.rows_affected() == 1)
    }

    async fn publish(
        &self,
        identity: UrlImportIdentity,
        candidate_id: Uuid,
        asset: UrlAssetFiles,
    ) -> Result<bool, String> {
        let mut tx = self.pool.begin().await.map_err(worker_db_error)?;
        let metadata = sqlx::query_as::<_, (String, String, Option<String>, bool)>(
            "SELECT source_host, display_name, description, workspace_id = $1 AND
                    active_attempt_id = $3 AND status = 'RUNNING' AS owned
             FROM url_import_jobs WHERE id = $2 AND workspace_id = $1 FOR UPDATE",
        )
        .bind(identity.workspace_id)
        .bind(identity.job_id)
        .bind(candidate_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(worker_db_error)?;
        let Some((host, name, description, true)) = metadata else {
            return Ok(false);
        };
        let name = if name.is_empty() {
            std::path::Path::new(&asset.file_name)
                .file_stem()
                .and_then(|name| name.to_str())
                .and_then(|name| crate::raw_assets::RawAssetName::new(name).ok())
                .map(|name| name.into_inner())
                .unwrap_or_else(|| host.clone())
        } else {
            name
        };
        PostgresRawRepository::insert_raw_asset(
            &mut tx, candidate_id, identity.workspace_id, name.clone(), description, "URL",
            asset.original_path, serde_json::json!({
                "source_host": host, "file_name": asset.file_name, "imported_at": chrono::Utc::now(),
            }), asset.files,
        ).await.map_err(|_| "Could not publish URL import asset".to_string())?;
        sqlx::query(
            "UPDATE url_import_jobs SET status = 'COMPLETED', raw_asset_id = $3,
                display_name = $4, file_name = $5, execution_url = NULL, active_attempt_id = NULL,
                completed_at = now() WHERE workspace_id = $1 AND id = $2",
        )
        .bind(identity.workspace_id)
        .bind(identity.job_id)
        .bind(candidate_id)
        .bind(name)
        .bind(asset.file_name)
        .execute(&mut *tx)
        .await
        .map_err(worker_db_error)?;
        sqlx::query("DELETE FROM url_import_candidates WHERE id = $1")
            .bind(candidate_id)
            .execute(&mut *tx)
            .await
            .map_err(worker_db_error)?;
        tx.commit().await.map_err(worker_db_error)?;
        Ok(true)
    }

    async fn terminate(
        &self,
        identity: UrlImportIdentity,
        code: &'static str,
        message: &'static str,
        cancelled: bool,
        expected_attempt: Option<Uuid>,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE url_import_jobs SET status = $3, error_code = $4, error_message = $5,
                completed_at = now(), execution_url = NULL, active_attempt_id = NULL
             WHERE workspace_id = $1 AND id = $2 AND status IN ('QUEUED', 'RUNNING')
               AND ($6::uuid IS NULL OR active_attempt_id = $6)",
        )
        .bind(identity.workspace_id)
        .bind(identity.job_id)
        .bind(if cancelled { "CANCELLED" } else { "FAILED" })
        .bind(code)
        .bind(message)
        .bind(expected_attempt)
        .execute(&self.pool)
        .await
        .map_err(worker_db_error)?;
        Ok(())
    }

    async fn reconcile_dispatch_failures(&self) -> Result<(), String> {
        sqlx::query(
            "UPDATE url_import_jobs job SET status = 'FAILED', error_code = 'DISPATCH_FAILED',
                 error_message = 'Could not dispatch URL import', completed_at = now(), execution_url = NULL
             FROM workflow_dispatch_outbox box
             WHERE job.status = 'QUEUED' AND box.status = 'FAILED' AND box.task_kind = 'url_raw_import'
               AND box.task_id = job.id AND box.workspace_id = job.workspace_id",
        ).execute(&self.pool).await.map_err(worker_db_error)?;
        Ok(())
    }

    async fn due_workflows(&self) -> Result<Vec<UrlImportIdentity>, String> {
        sqlx::query_as::<_, (Uuid, Uuid)>(
            "WITH due AS (
                SELECT job.id FROM url_import_jobs job
                JOIN workflow_dispatch_outbox box
                   ON box.task_kind = 'url_raw_import' AND box.task_id = job.id
                WHERE job.status IN ('QUEUED', 'RUNNING') AND box.status = 'ACKNOWLEDGED'
                  AND box.updated_at < now() - interval '1 minute'
                  AND (job.last_reconciled_at IS NULL OR job.last_reconciled_at < now() - interval '1 minute')
                ORDER BY job.last_reconciled_at NULLS FIRST, job.created_at LIMIT 50
                FOR UPDATE OF job SKIP LOCKED
             ) UPDATE url_import_jobs job SET last_reconciled_at = now() FROM due
               WHERE job.id = due.id RETURNING job.workspace_id, job.id",
        )
        .fetch_all(&self.pool).await
        .map(|rows| rows.into_iter().map(|(workspace_id, job_id)| UrlImportIdentity { workspace_id, job_id }).collect())
        .map_err(worker_db_error)
    }

    async fn expired_candidates(&self) -> Result<Vec<Uuid>, String> {
        sqlx::query_scalar(
            "SELECT candidate.id FROM url_import_candidates candidate
             WHERE candidate.reclaim_after <= now()
             AND NOT EXISTS (SELECT 1 FROM url_import_jobs job
                WHERE job.id = candidate.job_id AND job.active_attempt_id = candidate.id)
             ORDER BY candidate.reclaim_after LIMIT 100",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(worker_db_error)
    }

    async fn forget_candidate(&self, candidate_id: Uuid) -> Result<(), String> {
        sqlx::query("DELETE FROM url_import_candidates WHERE id = $1")
            .bind(candidate_id)
            .execute(&self.pool)
            .await
            .map_err(worker_db_error)?;
        Ok(())
    }
}
