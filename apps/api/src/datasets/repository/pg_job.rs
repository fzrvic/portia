use std::sync::Arc;

use super::super::model::DatasetReconciliationJob;
use super::*;
use crate::temporal::{
    commands::DatasetReconciliationCommand,
    pg_dispatch::PostgresWorkflowDispatchOutboxRepository,
    routing::{WorkflowRouter, WorkflowRoutingPolicy},
    task_dispatch::WorkflowDispatchEnvelope,
    task_identity::DurableTaskKind,
};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Clone)]
pub struct PostgresDatasetJobRepository {
    pool: PgPool,
    router: Arc<dyn WorkflowRouter>,
}

impl PostgresDatasetJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self::with_router(pool, Arc::new(WorkflowRoutingPolicy::rust_only()))
    }

    pub fn with_router(pool: PgPool, router: Arc<dyn WorkflowRouter>) -> Self {
        Self { pool, router }
    }
}

#[async_trait::async_trait]
impl DatasetJobRepository for PostgresDatasetJobRepository {
    async fn create_reconciliation_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        dataset_id: Uuid,
        operation: &str,
        name: Option<String>,
        description: Option<String>,
        table_ids: Vec<Uuid>,
        workflow_id: String,
    ) -> Result<DatasetReconciliationJob, String> {
        let kind = DurableTaskKind::DatasetReconciliation;
        let expected_workflow_id = kind.format_workflow_id(id);
        if workflow_id != expected_workflow_id {
            return Err(format!(
                "Dataset reconciliation workflow_id '{workflow_id}' does not match expected '{expected_workflow_id}'"
            ));
        }
        let command = DatasetReconciliationCommand::new(
            id,
            workspace_id,
            dataset_id,
            operation,
            name.clone(),
            description.clone(),
            table_ids.clone(),
        )?;
        let route = self.router.route(kind, workspace_id);
        let envelope = WorkflowDispatchEnvelope::from_command_for_route(
            kind,
            id,
            workspace_id,
            workflow_id.clone(),
            route,
            &command,
        )?;
        let table_ids_json = serde_json::to_value(&table_ids).map_err(|e| e.to_string())?;

        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let inserted = sqlx::query_as::<_, DatasetReconciliationJob>(
            "INSERT INTO dataset_reconciliation_jobs(id,workspace_id,dataset_id,operation,requested_name,requested_description,requested_table_ids,workflow_id) VALUES($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT (id) DO NOTHING RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(dataset_id)
        .bind(operation)
        .bind(&name)
        .bind(&description)
        .bind(table_ids_json)
        .bind(&workflow_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let job = match inserted {
            Some(job) => {
                PostgresWorkflowDispatchOutboxRepository::enqueue_conn(&mut tx, &envelope).await?;
                job
            }
            None => {
                let existing = sqlx::query_as::<_, DatasetReconciliationJob>(
                    "SELECT * FROM dataset_reconciliation_jobs WHERE id = $1 AND workspace_id = $2",
                )
                .bind(id)
                .bind(workspace_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(|| {
                    "Dataset reconciliation job ID conflicts with another workspace".to_string()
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

    async fn fail_reconciliation_job(&self, id: Uuid, error: &str) -> Result<(), String> {
        sqlx::query(
            "UPDATE dataset_reconciliation_jobs SET status = 'FAILED', error_message = $2, completed_at = NOW() WHERE id = $1"
        )
        .bind(id)
        .bind(error)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn get_dataset_reconciliation_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
            "SELECT * FROM dataset_reconciliation_jobs WHERE id=$1 AND workspace_id=$2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn start_reconciliation_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
            "UPDATE dataset_reconciliation_jobs SET status='RUNNING', started_at=COALESCE(started_at,NOW()), error_message=NULL WHERE id=$1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn complete_reconciliation_job(&self, id: Uuid) -> Result<(), String> {
        sqlx::query(
            "UPDATE dataset_reconciliation_jobs SET status='COMPLETED',completed_at=NOW(),error_message=NULL WHERE id=$1"
        )
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn find_reconciliation_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
            "SELECT * FROM dataset_reconciliation_jobs WHERE id=$1",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }
}
