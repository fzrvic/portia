use crate::repositories::DatasetReconciliationJob;
use sqlx::PgPool;
use uuid::Uuid;

#[async_trait::async_trait]
pub trait DatasetJobRepository: Send + Sync {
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
    ) -> Result<DatasetReconciliationJob, sqlx::Error>;
    async fn fail_reconciliation_job(&self, id: Uuid, error: &str) -> Result<(), sqlx::Error>;
    async fn get_dataset_reconciliation_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, sqlx::Error>;
    async fn start_reconciliation_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, sqlx::Error>;
    async fn complete_reconciliation_job(&self, id: Uuid) -> Result<(), sqlx::Error>;
    async fn find_reconciliation_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, sqlx::Error>;
}

#[derive(Clone)]
pub struct PostgresDatasetJobRepository {
    pool: PgPool,
}

impl PostgresDatasetJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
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
    ) -> Result<DatasetReconciliationJob, sqlx::Error> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
            "INSERT INTO dataset_reconciliation_jobs(id,workspace_id,dataset_id,operation,requested_name,requested_description,requested_table_ids,workflow_id) VALUES($1,$2,$3,$4,$5,$6,$7,$8) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(dataset_id)
        .bind(operation)
        .bind(name)
        .bind(description)
        .bind(serde_json::to_value(table_ids).unwrap())
        .bind(workflow_id)
        .fetch_one(&self.pool)
        .await
    }

    async fn fail_reconciliation_job(&self, id: Uuid, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE dataset_reconciliation_jobs SET status = 'FAILED', error_message = $2, completed_at = NOW() WHERE id = $1"
        )
        .bind(id)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn get_dataset_reconciliation_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM dataset_reconciliation_jobs WHERE id=$1 AND workspace_id=$2")
            .bind(job_id)
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await
    }

    async fn start_reconciliation_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, sqlx::Error> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
            "UPDATE dataset_reconciliation_jobs SET status='RUNNING', started_at=COALESCE(started_at,NOW()), error_message=NULL WHERE id=$1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn complete_reconciliation_job(&self, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE dataset_reconciliation_jobs SET status='COMPLETED',completed_at=NOW(),error_message=NULL WHERE id=$1"
        )
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn find_reconciliation_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, sqlx::Error> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
            "SELECT * FROM dataset_reconciliation_jobs WHERE id=$1",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
    }
}
