use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use super::error::DbtRepositoryError;
use super::materialization::DbtMaterializationRepository;
use crate::dbt::model::{DbtMaterializationRun, MaterializationStatus};
use crate::temporal::{
    commands::DbtMaterializationCommand,
    pg_dispatch::PostgresWorkflowDispatchOutboxRepository,
    routing::{WorkflowRouter, WorkflowRoutingPolicy},
    task_dispatch::WorkflowDispatchEnvelope,
    task_identity::DurableTaskKind,
};

#[derive(sqlx::FromRow)]
struct DbtMaterializationRunRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    pub revision_id: Uuid,
    pub model_id: Uuid,
    pub workflow_id: String,
    pub status: String,
    pub relation_name: Option<String>,
    pub target_database_path: Option<String>,
    pub manifest_key: Option<String>,
    pub run_results_key: Option<String>,
    pub logs_key: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub artifacts_purged_at: Option<DateTime<Utc>>,
}

impl From<DbtMaterializationRunRow> for DbtMaterializationRun {
    fn from(row: DbtMaterializationRunRow) -> Self {
        let status = row
            .status
            .parse::<MaterializationStatus>()
            .unwrap_or(MaterializationStatus::Queued);
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            project_id: row.project_id,
            revision_id: row.revision_id,
            model_id: row.model_id,
            workflow_id: row.workflow_id,
            status,
            relation_name: row.relation_name,
            target_database_path: row.target_database_path,
            manifest_key: row.manifest_key,
            run_results_key: row.run_results_key,
            logs_key: row.logs_key,
            error_message: row.error_message,
            created_at: row.created_at,
            started_at: row.started_at,
            completed_at: row.completed_at,
            artifacts_purged_at: row.artifacts_purged_at,
        }
    }
}

#[derive(Clone)]
pub struct PostgresDbtMaterializationRepository {
    pool: PgPool,
    router: Arc<dyn WorkflowRouter>,
}

impl PostgresDbtMaterializationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self::with_router(pool, Arc::new(WorkflowRoutingPolicy::rust_only()))
    }

    pub fn with_router(pool: PgPool, router: Arc<dyn WorkflowRouter>) -> Self {
        Self { pool, router }
    }
}

#[async_trait::async_trait]
impl DbtMaterializationRepository for PostgresDbtMaterializationRepository {
    async fn create(
        &self,
        run_id: Uuid,
        workspace_id: Uuid,
        project_id: Uuid,
        revision_id: Uuid,
        model_id: Uuid,
        workflow_id: &str,
    ) -> Result<DbtMaterializationRun, DbtRepositoryError> {
        let kind = DurableTaskKind::DbtMaterialization;
        let expected_workflow_id = kind.format_workflow_id(run_id);
        if workflow_id != expected_workflow_id {
            return Err(DbtRepositoryError::new(format!(
                "dbt materialization workflow_id '{workflow_id}' does not match expected '{expected_workflow_id}'"
            )));
        }
        let command = DbtMaterializationCommand::new(
            run_id,
            workspace_id,
            project_id,
            model_id,
            revision_id,
        )
        .map_err(DbtRepositoryError::new)?;
        let route = self.router.route(kind, workspace_id);
        let envelope = WorkflowDispatchEnvelope::from_command_for_route(
            kind,
            run_id,
            workspace_id,
            workflow_id.to_string(),
            route,
            &command,
        )
        .map_err(DbtRepositoryError::new)?;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| DbtRepositoryError::new(e.to_string()))?;

        let inserted = sqlx::query_as::<_, DbtMaterializationRunRow>(
            "INSERT INTO dbt_materialization_runs (id,workspace_id,project_id,revision_id,model_id,workflow_id) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING RETURNING *",
        )
        .bind(run_id)
        .bind(workspace_id)
        .bind(project_id)
        .bind(revision_id)
        .bind(model_id)
        .bind(workflow_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DbtRepositoryError::new(e.to_string()))?;

        let row = match inserted {
            Some(row) => {
                PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope)
                    .await
                    .map_err(DbtRepositoryError::new)?;
                row
            }
            None => {
                if let Some(existing) = sqlx::query_as::<_, DbtMaterializationRunRow>(
                    "SELECT * FROM dbt_materialization_runs WHERE id = $1 AND workspace_id = $2",
                )
                .bind(run_id)
                .bind(workspace_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| DbtRepositoryError::new(e.to_string()))?
                {
                    if !PostgresWorkflowDispatchOutboxRepository::exists_for_task_conn(
                        &mut tx, kind, run_id,
                    )
                    .await
                    .map_err(DbtRepositoryError::new)?
                    {
                        PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope)
                            .await
                            .map_err(DbtRepositoryError::new)?;
                    }
                    existing
                } else {
                    sqlx::query_as::<_, DbtMaterializationRunRow>(
                        "SELECT * FROM dbt_materialization_runs WHERE workspace_id=$1 AND model_id=$2 AND status IN ('QUEUED','RUNNING') ORDER BY created_at DESC LIMIT 1",
                    )
                    .bind(workspace_id)
                    .bind(model_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| DbtRepositoryError::new(e.to_string()))?
                    .ok_or_else(|| {
                        DbtRepositoryError::new(
                            "dbt materialization run ID conflicts with another workspace",
                        )
                    })?
                }
            }
        };

        tx.commit()
            .await
            .map_err(|e| DbtRepositoryError::new(e.to_string()))?;
        Ok(row.into())
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        run_id: Uuid,
    ) -> Result<Option<DbtMaterializationRun>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtMaterializationRunRow>(
            "SELECT * FROM dbt_materialization_runs WHERE workspace_id=$1 AND id=$2",
        )
        .bind(workspace_id)
        .bind(run_id)
        .fetch_optional(&self.pool)
        .await
        .map(|opt| opt.map(Into::into))
        .map_err(Into::into)
    }

    async fn find_by_id(
        &self,
        run_id: Uuid,
    ) -> Result<Option<DbtMaterializationRun>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtMaterializationRunRow>(
            "SELECT * FROM dbt_materialization_runs WHERE id=$1",
        )
        .bind(run_id)
        .fetch_optional(&self.pool)
        .await
        .map(|opt| opt.map(Into::into))
        .map_err(Into::into)
    }

    async fn list(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<DbtMaterializationRun>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtMaterializationRunRow>(
            "SELECT * FROM dbt_materialization_runs WHERE workspace_id=$1 ORDER BY created_at DESC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map(|rows| rows.into_iter().map(Into::into).collect())
        .map_err(Into::into)
    }

    async fn start(
        &self,
        run_id: Uuid,
    ) -> Result<Option<DbtMaterializationRun>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtMaterializationRunRow>("UPDATE dbt_materialization_runs SET status='RUNNING',started_at=COALESCE(started_at,NOW()),error_message=NULL WHERE id=$1 AND status='QUEUED' RETURNING *")
            .bind(run_id)
            .fetch_optional(&self.pool)
            .await
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    async fn fail(&self, run_id: Uuid, error: &str) -> Result<(), DbtRepositoryError> {
        sqlx::query("UPDATE dbt_materialization_runs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1").bind(run_id).bind(error).execute(&self.pool).await?;
        Ok(())
    }

    async fn cancel(&self, run_id: Uuid, reason: &str) -> Result<(), DbtRepositoryError> {
        sqlx::query("UPDATE dbt_materialization_runs SET status='CANCELLED',error_message=$2,completed_at=NOW() WHERE id=$1 AND status IN ('QUEUED','RUNNING')")
            .bind(run_id)
            .bind(reason)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn complete(
        &self,
        run_id: Uuid,
        relation_name: &str,
        target_database_path: &str,
        manifest_key: &str,
        run_results_key: &str,
        logs_key: &str,
    ) -> Result<(), DbtRepositoryError> {
        sqlx::query("UPDATE dbt_materialization_runs SET status='COMPLETED',relation_name=$2,target_database_path=$3,manifest_key=$4,run_results_key=$5,logs_key=$6,error_message=NULL,completed_at=NOW() WHERE id=$1")
            .bind(run_id).bind(relation_name).bind(target_database_path).bind(manifest_key).bind(run_results_key).bind(logs_key).execute(&self.pool).await?;
        Ok(())
    }

    async fn list_expired_artifacts(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<DbtMaterializationRun>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtMaterializationRunRow>(
            "SELECT * FROM dbt_materialization_runs WHERE status IN ('COMPLETED','FAILED','CANCELLED') AND completed_at < $1 AND artifacts_purged_at IS NULL ORDER BY completed_at ASC",
        )
        .bind(cutoff)
        .fetch_all(&self.pool)
        .await
        .map(|rows| rows.into_iter().map(Into::into).collect())
        .map_err(Into::into)
    }

    async fn mark_artifacts_purged(&self, run_id: Uuid) -> Result<(), DbtRepositoryError> {
        sqlx::query("UPDATE dbt_materialization_runs SET target_database_path=NULL,manifest_key=NULL,run_results_key=NULL,logs_key=NULL,artifacts_purged_at=NOW() WHERE id=$1 AND artifacts_purged_at IS NULL")
            .bind(run_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{DbtMaterializationRun, DbtMaterializationRunRow};

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let project_id = Uuid::new_v4();
        let revision_id = Uuid::new_v4();
        let model_id = Uuid::new_v4();
        let created_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 0, 0).unwrap();

        let row_with_nulls = DbtMaterializationRunRow {
            id,
            workspace_id,
            project_id,
            revision_id,
            model_id,
            workflow_id: "wf-1".to_string(),
            status: "QUEUED".to_string(),
            relation_name: None,
            target_database_path: None,
            manifest_key: None,
            run_results_key: None,
            logs_key: None,
            error_message: None,
            created_at,
            started_at: None,
            completed_at: None,
            artifacts_purged_at: None,
        };

        let run: DbtMaterializationRun = row_with_nulls.into();
        assert_eq!(run.id, id);
        assert_eq!(run.workspace_id, workspace_id);
        assert_eq!(run.project_id, project_id);
        assert_eq!(run.revision_id, revision_id);
        assert_eq!(run.model_id, model_id);
        assert_eq!(run.workflow_id, "wf-1");
        assert_eq!(run.status, crate::dbt::model::MaterializationStatus::Queued);
        assert!(run.relation_name.is_none());
        assert!(run.target_database_path.is_none());
        assert!(run.manifest_key.is_none());
        assert!(run.run_results_key.is_none());
        assert!(run.logs_key.is_none());
        assert!(run.error_message.is_none());
        assert_eq!(run.created_at, created_at);
        assert!(run.started_at.is_none());
        assert!(run.completed_at.is_none());
        assert!(run.artifacts_purged_at.is_none());

        let started_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 1, 0).unwrap();
        let completed_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 2, 0).unwrap();
        let purged_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 3, 0).unwrap();

        let row_populated = DbtMaterializationRunRow {
            id,
            workspace_id,
            project_id,
            revision_id,
            model_id,
            workflow_id: "wf-2".to_string(),
            status: "COMPLETED".to_string(),
            relation_name: Some("orders".to_string()),
            target_database_path: Some("/tmp/orders.duckdb".to_string()),
            manifest_key: Some("manifest.json".to_string()),
            run_results_key: Some("run_results.json".to_string()),
            logs_key: Some("logs.txt".to_string()),
            error_message: Some("no error".to_string()),
            created_at,
            started_at: Some(started_at),
            completed_at: Some(completed_at),
            artifacts_purged_at: Some(purged_at),
        };

        let run_populated: DbtMaterializationRun = row_populated.into();
        assert_eq!(run_populated.relation_name.as_deref(), Some("orders"));
        assert_eq!(
            run_populated.target_database_path.as_deref(),
            Some("/tmp/orders.duckdb")
        );
        assert_eq!(run_populated.manifest_key.as_deref(), Some("manifest.json"));
        assert_eq!(
            run_populated.run_results_key.as_deref(),
            Some("run_results.json")
        );
        assert_eq!(run_populated.logs_key.as_deref(), Some("logs.txt"));
        assert_eq!(run_populated.error_message.as_deref(), Some("no error"));
        assert_eq!(run_populated.started_at, Some(started_at));
        assert_eq!(run_populated.completed_at, Some(completed_at));
        assert_eq!(run_populated.artifacts_purged_at, Some(purged_at));
    }
}
