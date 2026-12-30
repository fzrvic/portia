use std::sync::Arc;

use super::super::model::LakeImportJob;
use super::*;
use crate::temporal::{
    commands::LakeIngestionCommand,
    pg_dispatch::PostgresWorkflowDispatchOutboxRepository,
    routing::{WorkflowRouter, WorkflowRoutingPolicy},
    task_dispatch::WorkflowDispatchEnvelope,
    task_identity::DurableTaskKind,
};
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone)]
pub struct PostgresLakeJobRepository {
    pool: PgPool,
    router: Arc<dyn WorkflowRouter>,
}

impl PostgresLakeJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self::with_router(pool, Arc::new(WorkflowRoutingPolicy::rust_only()))
    }

    pub fn with_router(pool: PgPool, router: Arc<dyn WorkflowRouter>) -> Self {
        Self { pool, router }
    }
}

#[async_trait::async_trait]
impl LakeJobRepository for PostgresLakeJobRepository {
    async fn create_lake_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        workflow_id: String,
        raw_file_ids: Vec<Uuid>,
        table_names: HashMap<Uuid, String>,
    ) -> Result<LakeImportJob, String> {
        let kind = DurableTaskKind::LakeIngestion;
        let expected_workflow_id = kind.format_workflow_id(id);
        if workflow_id != expected_workflow_id {
            return Err(format!(
                "Lake import workflow_id '{workflow_id}' does not match expected '{expected_workflow_id}'"
            ));
        }
        let command = LakeIngestionCommand::new(id, workspace_id, raw_file_ids.clone(), table_names.clone())?;
        let route = self.router.route(kind, workspace_id);
        let envelope = WorkflowDispatchEnvelope::from_command_for_route(
            kind,
            id,
            workspace_id,
            workflow_id.clone(),
            route,
            &command,
        )?;
        let raw_file_ids_json = serde_json::to_value(&raw_file_ids).map_err(|e| e.to_string())?;
        let table_names_json = serde_json::to_value(&table_names).map_err(|e| e.to_string())?;

        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let inserted = sqlx::query_as::<_, LakeImportJob>(
            "INSERT INTO lake_import_jobs (id,workspace_id,workflow_id,raw_file_ids,table_names) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (id) DO NOTHING RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(&workflow_id)
        .bind(raw_file_ids_json)
        .bind(table_names_json)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let job = match inserted {
            Some(job) => {
                PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope).await?;
                job
            }
            None => {
                let existing = sqlx::query_as::<_, LakeImportJob>(
                    "SELECT * FROM lake_import_jobs WHERE id = $1 AND workspace_id = $2",
                )
                .bind(id)
                .bind(workspace_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Lake import job ID conflicts with another workspace".to_string())?;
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

    async fn fail_lake_import_job(&self, id: Uuid, error: &str) -> Result<(), String> {
        sqlx::query(
            "UPDATE lake_import_jobs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1"
        )
        .bind(id)
        .bind(error)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn get_lake_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, String> {
        sqlx::query_as::<_, LakeImportJob>(
            "SELECT * FROM lake_import_jobs WHERE id=$1 AND workspace_id=$2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn start_lake_import_job(&self, job_id: Uuid) -> Result<Option<LakeImportJob>, String> {
        sqlx::query_as::<_, LakeImportJob>(
            "UPDATE lake_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), error_message = NULL WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn complete_lake_import_job(
        &self,
        id: Uuid,
        created_table_ids: &[Uuid],
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE lake_import_jobs SET status='COMPLETED', created_table_ids=$2, completed_at=NOW(), error_message=NULL WHERE id=$1"
        )
        .bind(id)
        .bind(serde_json::to_value(created_table_ids).map_err(|e| e.to_string())?)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn find_lake_import_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, String> {
        sqlx::query_as::<_, LakeImportJob>("SELECT * FROM lake_import_jobs WHERE id=$1")
            .bind(job_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }
}
