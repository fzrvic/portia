use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::datasets::materialization::{
    EnvironmentLakeRefreshState, LakeRefreshScope, WorkspaceLakeRefreshJob,
    WorkspaceLakeRefreshRepository,
};
use crate::temporal::{
    commands::WorkspaceLakeRefreshCommand,
    pg_dispatch::PostgresWorkflowDispatchOutboxRepository,
    routing::{WorkflowRouter, WorkflowRoutingPolicy},
    task_dispatch::WorkflowDispatchEnvelope,
    task_identity::DurableTaskKind,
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
    router: Arc<dyn WorkflowRouter>,
}

impl PostgresWorkspaceLakeRefreshRepository {
    pub fn new(pool: PgPool) -> Self {
        Self::with_router(pool, Arc::new(WorkflowRoutingPolicy::rust_only()))
    }

    pub fn with_router(pool: PgPool, router: Arc<dyn WorkflowRouter>) -> Self {
        Self { pool, router }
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
        event_ids: &[Uuid],
        scope: &LakeRefreshScope,
    ) -> Result<WorkspaceLakeRefreshJob, String> {
        let kind = DurableTaskKind::WorkspaceLakeRefresh;
        let expected_workflow_id = kind.format_workflow_id(job_id);
        if workflow_id != expected_workflow_id {
            return Err(format!(
                "Workspace lake refresh workflow_id '{workflow_id}' does not match expected '{expected_workflow_id}'"
            ));
        }
        let command = WorkspaceLakeRefreshCommand::new(
            job_id,
            workspace_id,
            event_ids.to_vec(),
            scope.clone(),
        )?;
        let route = self.router.route(kind, workspace_id);
        let envelope = WorkflowDispatchEnvelope::from_command_for_route(
            kind,
            job_id,
            workspace_id,
            workflow_id.to_string(),
            route,
            &command,
        )?;

        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let inserted = sqlx::query_as::<_, WorkspaceLakeRefreshJobRow>(
            "INSERT INTO workspace_lake_refresh_jobs (id,workspace_id,workflow_id) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING RETURNING *",
        )
        .bind(job_id)
        .bind(workspace_id)
        .bind(workflow_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let row = match inserted {
            Some(row) => {
                PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope).await?;
                row
            }
            None => {
                if let Some(existing) = sqlx::query_as::<_, WorkspaceLakeRefreshJobRow>(
                    "SELECT * FROM workspace_lake_refresh_jobs WHERE id = $1 AND workspace_id = $2",
                )
                .bind(job_id)
                .bind(workspace_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?
                {
                    if !PostgresWorkflowDispatchOutboxRepository::exists_for_task_conn(
                        &mut tx, kind, job_id,
                    )
                    .await?
                    {
                        PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope)
                            .await?;
                    }
                    existing
                } else {
                    sqlx::query_as::<_, WorkspaceLakeRefreshJobRow>(
                        "SELECT * FROM workspace_lake_refresh_jobs WHERE workspace_id=$1 AND status IN ('QUEUED','RUNNING') ORDER BY created_at DESC LIMIT 1",
                    )
                    .bind(workspace_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| {
                        "Workspace lake refresh job ID conflicts with another workspace".to_string()
                    })?
                }
            }
        };

        tx.commit().await.map_err(|e| e.to_string())?;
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
             FROM data_environments e
             LEFT JOIN environment_lake_refresh_state s ON s.environment_id = e.id
             WHERE e.workspace_id = $1 AND e.provider_type = 'DUCKDB'
             ORDER BY e.created_at",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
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
