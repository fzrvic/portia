use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct WorkspaceLakeRefreshJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}
#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct EnvironmentLakeRefreshState {
    pub environment_id: Uuid,
    pub environment_name: String,
    pub provider_type: String,
    pub applied_lake_revision: i64,
    pub refresh_job_id: Uuid,
    pub applied_at: DateTime<Utc>,
}
#[async_trait::async_trait]
pub trait WorkspaceLakeRefreshRepository: Send + Sync {
    async fn active_for_workspace(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<WorkspaceLakeRefreshJob>, sqlx::Error>;
    async fn create_or_find_active(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
        workflow_id: &str,
    ) -> Result<WorkspaceLakeRefreshJob, sqlx::Error>;
    async fn start(&self, job_id: Uuid) -> Result<Option<WorkspaceLakeRefreshJob>, sqlx::Error>;
    async fn complete(&self, job_id: Uuid) -> Result<(), sqlx::Error>;
    async fn fail(&self, job_id: Uuid, error: &str) -> Result<(), sqlx::Error>;
    async fn record_applied_revision(
        &self,
        job_id: Uuid,
        environment_ids: &[Uuid],
        lake_revision: i64,
    ) -> Result<(), sqlx::Error>;
    async fn list_applied_revisions(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<EnvironmentLakeRefreshState>, sqlx::Error>;
}
#[derive(Clone)]
pub struct PostgresWorkspaceLakeRefreshRepository {
    pool: PgPool,
}
impl PostgresWorkspaceLakeRefreshRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}
#[async_trait::async_trait]
impl WorkspaceLakeRefreshRepository for PostgresWorkspaceLakeRefreshRepository {
    async fn active_for_workspace(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<WorkspaceLakeRefreshJob>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM workspace_lake_refresh_jobs WHERE workspace_id=$1 AND status IN ('QUEUED','RUNNING') ORDER BY created_at DESC LIMIT 1")
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await
    }
    async fn create_or_find_active(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
        workflow_id: &str,
    ) -> Result<WorkspaceLakeRefreshJob, sqlx::Error> {
        if let Some(job) = self.active_for_workspace(workspace_id).await? {
            return Ok(job);
        }
        match sqlx::query_as("INSERT INTO workspace_lake_refresh_jobs (id,workspace_id,workflow_id) VALUES ($1,$2,$3) RETURNING *")
            .bind(job_id)
            .bind(workspace_id)
            .bind(workflow_id)
            .fetch_one(&self.pool)
            .await
        {
            Ok(job) => Ok(job),
            Err(error)
                if error
                    .as_database_error()
                    .is_some_and(|database_error| database_error.is_unique_violation()) => self
                .active_for_workspace(workspace_id)
                .await?
                .ok_or(error),
            Err(error) => Err(error),
        }
    }
    async fn start(&self, job_id: Uuid) -> Result<Option<WorkspaceLakeRefreshJob>, sqlx::Error> {
        sqlx::query_as("UPDATE workspace_lake_refresh_jobs SET status='RUNNING',started_at=NOW(),error_message=NULL WHERE id=$1 AND status='QUEUED' RETURNING *").bind(job_id).fetch_optional(&self.pool).await
    }
    async fn complete(&self, job_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE workspace_lake_refresh_jobs SET status='COMPLETED',completed_at=NOW() WHERE id=$1").bind(job_id).execute(&self.pool).await?;
        Ok(())
    }
    async fn fail(&self, job_id: Uuid, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE workspace_lake_refresh_jobs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1").bind(job_id).bind(error).execute(&self.pool).await?;
        Ok(())
    }
    async fn record_applied_revision(
        &self,
        job_id: Uuid,
        environment_ids: &[Uuid],
        lake_revision: i64,
    ) -> Result<(), sqlx::Error> {
        for environment_id in environment_ids {
            sqlx::query("INSERT INTO environment_lake_refresh_state (environment_id,applied_lake_revision,refresh_job_id) VALUES ($1,$2,$3) ON CONFLICT (environment_id) DO UPDATE SET applied_lake_revision=EXCLUDED.applied_lake_revision,refresh_job_id=EXCLUDED.refresh_job_id,applied_at=NOW()")
                .bind(environment_id)
                .bind(lake_revision)
                .bind(job_id)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }
    async fn list_applied_revisions(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<EnvironmentLakeRefreshState>, sqlx::Error> {
        sqlx::query_as("SELECT s.environment_id,e.name AS environment_name,e.provider_type,s.applied_lake_revision,s.refresh_job_id,s.applied_at FROM environment_lake_refresh_state s JOIN data_environments e ON e.id=s.environment_id WHERE e.workspace_id=$1 ORDER BY e.name")
            .bind(workspace_id)
            .fetch_all(&self.pool)
            .await
    }
}
