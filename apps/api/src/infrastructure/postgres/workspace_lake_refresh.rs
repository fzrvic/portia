use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::workspace_lake_refresh::{
    EnvironmentLakeRefreshState, WorkspaceLakeRefreshJob, WorkspaceLakeRefreshRepository,
};

#[derive(Debug, Clone, FromRow)]
struct WorkspaceLakeRefreshJobRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl From<WorkspaceLakeRefreshJobRow> for WorkspaceLakeRefreshJob {
    fn from(row: WorkspaceLakeRefreshJobRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            workflow_id: row.workflow_id,
            status: row.status,
            error_message: row.error_message,
            created_at: row.created_at,
            started_at: row.started_at,
            completed_at: row.completed_at,
        }
    }
}

#[derive(Debug, Clone, FromRow)]
struct EnvironmentLakeRefreshStateRow {
    pub environment_id: Uuid,
    pub environment_name: String,
    pub provider_type: String,
    pub applied_lake_revision: i64,
    pub refresh_job_id: Uuid,
    pub applied_at: DateTime<Utc>,
}

impl From<EnvironmentLakeRefreshStateRow> for EnvironmentLakeRefreshState {
    fn from(row: EnvironmentLakeRefreshStateRow) -> Self {
        Self {
            environment_id: row.environment_id,
            environment_name: row.environment_name,
            provider_type: row.provider_type,
            applied_lake_revision: row.applied_lake_revision,
            refresh_job_id: row.refresh_job_id,
            applied_at: row.applied_at,
        }
    }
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
    ) -> Result<Option<WorkspaceLakeRefreshJob>, String> {
        let row: Option<WorkspaceLakeRefreshJobRow> = sqlx::query_as(
            "SELECT * FROM workspace_lake_refresh_jobs WHERE workspace_id=$1 AND status IN ('QUEUED','RUNNING') ORDER BY created_at DESC LIMIT 1",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn create_or_find_active(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
        workflow_id: &str,
    ) -> Result<WorkspaceLakeRefreshJob, String> {
        if let Some(job) = self.active_for_workspace(workspace_id).await? {
            return Ok(job);
        }
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row = match sqlx::query_as::<_, WorkspaceLakeRefreshJobRow>("INSERT INTO workspace_lake_refresh_jobs (id,workspace_id,workflow_id) VALUES ($1,$2,$3) RETURNING *")
            .bind(job_id)
            .bind(workspace_id)
            .bind(workflow_id)
            .fetch_one(&mut *tx)
            .await
        {
            Ok(row) => {
                let dispatch_envelope = crate::application::ports::task_dispatch::WorkflowDispatchEnvelope {
                    id: Uuid::new_v4(),
                    task_kind: crate::application::durable_tasks::DurableTaskKind::WorkspaceLakeRefresh,
                    task_id: job_id,
                    workspace_id,
                    workflow_id: workflow_id.to_string(),
                    schema_version: 1,
                    command_payload: serde_json::json!({
                        "job_id": job_id,
                        "workspace_id": workspace_id,
                        "event_ids": Vec::<Uuid>::new(),
                        "scope": "FULL_WORKSPACE",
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
                row
            }
            Err(error)
                if error
                    .as_database_error()
                    .is_some_and(|database_error| database_error.is_unique_violation()) => {
                let _ = tx.rollback().await;
                return self
                    .active_for_workspace(workspace_id)
                    .await?
                    .ok_or_else(|| error.to_string());
            }
            Err(error) => return Err(error.to_string()),
        };
        Ok(row.into())
    }

    async fn start(&self, job_id: Uuid) -> Result<Option<WorkspaceLakeRefreshJob>, String> {
        let row: Option<WorkspaceLakeRefreshJobRow> = sqlx::query_as("UPDATE workspace_lake_refresh_jobs SET status='RUNNING',started_at=NOW(),error_message=NULL WHERE id=$1 AND status='QUEUED' RETURNING *")
            .bind(job_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn complete(&self, job_id: Uuid) -> Result<(), String> {
        sqlx::query("UPDATE workspace_lake_refresh_jobs SET status='COMPLETED',completed_at=NOW(),error_message=NULL WHERE id=$1")
            .bind(job_id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn fail(&self, job_id: Uuid, error: &str) -> Result<(), String> {
        sqlx::query("UPDATE workspace_lake_refresh_jobs SET status='FAILED',completed_at=NOW(),error_message=$2 WHERE id=$1")
            .bind(job_id)
            .bind(error)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn record_applied_revision(
        &self,
        job_id: Uuid,
        environment_ids: &[Uuid],
        lake_revision: i64,
    ) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        for environment_id in environment_ids {
            sqlx::query(
                "INSERT INTO environment_lake_refresh_state (environment_id,applied_lake_revision,refresh_job_id,applied_at)
                 VALUES ($1,$2,$3,NOW())
                 ON CONFLICT (environment_id) DO UPDATE SET
                   applied_lake_revision=EXCLUDED.applied_lake_revision,
                   refresh_job_id=EXCLUDED.refresh_job_id,
                   applied_at=EXCLUDED.applied_at",
            )
            .bind(environment_id)
            .bind(lake_revision)
            .bind(job_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn list_applied_revisions(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<EnvironmentLakeRefreshState>, String> {
        let rows: Vec<EnvironmentLakeRefreshStateRow> = sqlx::query_as(
            "SELECT e.id AS environment_id, e.name AS environment_name, e.provider_type,
                    COALESCE(s.applied_lake_revision, 0) AS applied_lake_revision,
                    COALESCE(s.refresh_job_id, '00000000-0000-0000-0000-000000000000'::uuid) AS refresh_job_id,
                    COALESCE(s.applied_at, e.created_at) AS applied_at
             FROM environments e
             LEFT JOIN environment_lake_refresh_state s ON s.environment_id = e.id
             WHERE e.workspace_id = $1
             ORDER BY e.created_at",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
    }
}

pub struct PostgresWorkspaceLockGuard {
    transaction: sqlx::Transaction<'static, sqlx::Postgres>,
}

#[async_trait::async_trait]
impl crate::application::ports::workspace_lake_refresh::WorkspaceLockGuard
    for PostgresWorkspaceLockGuard
{
    async fn release(self: Box<Self>) -> Result<(), String> {
        self.transaction.rollback().await.map_err(|e| e.to_string())
    }
}

#[derive(Clone)]
pub struct PostgresWorkspaceLockManager {
    pool: PgPool,
}

impl PostgresWorkspaceLockManager {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl crate::application::ports::workspace_lake_refresh::WorkspaceLockManager
    for PostgresWorkspaceLockManager
{
    async fn acquire_workspace_lock(
        &self,
        workspace_id: Uuid,
    ) -> Result<
        Box<dyn crate::application::ports::workspace_lake_refresh::WorkspaceLockGuard>,
        String,
    > {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(workspace_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Box::new(PostgresWorkspaceLockGuard { transaction: tx }))
    }
}

#[cfg(test)]

mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{
        EnvironmentLakeRefreshState, EnvironmentLakeRefreshStateRow, WorkspaceLakeRefreshJob,
        WorkspaceLakeRefreshJobRow,
    };

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let row = WorkspaceLakeRefreshJobRow {
            id,
            workspace_id,
            workflow_id: "test-workflow".to_string(),
            status: "QUEUED".to_string(),
            error_message: None,
            created_at: now,
            started_at: None,
            completed_at: None,
        };

        let job: WorkspaceLakeRefreshJob = row.into();
        assert_eq!(job.id, id);
        assert_eq!(job.status, "QUEUED");
        assert_eq!(job.error_message, None);

        let env_row = EnvironmentLakeRefreshStateRow {
            environment_id: id,
            environment_name: "prod".to_string(),
            provider_type: "DUCKDB".to_string(),
            applied_lake_revision: 10,
            refresh_job_id: id,
            applied_at: now,
        };

        let state: EnvironmentLakeRefreshState = env_row.into();
        assert_eq!(state.environment_name, "prod");
        assert_eq!(state.applied_lake_revision, 10);
    }
}
