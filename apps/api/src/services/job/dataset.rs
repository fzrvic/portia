use sqlx::PgPool;
use uuid::Uuid;
use crate::models::DatasetReconciliationJob;

pub async fn create_reconciliation_job(
    pool: &PgPool,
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
    .fetch_one(pool)
    .await
}

pub async fn fail_reconciliation_job(
    pool: &PgPool,
    id: Uuid,
    error: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE dataset_reconciliation_jobs SET status = 'FAILED', error_message = $2, completed_at = NOW() WHERE id = $1"
    )
    .bind(id)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_dataset_reconciliation_job(
    pool: &PgPool,
    workspace_id: Uuid,
    job_id: Uuid,
) -> Result<Option<DatasetReconciliationJob>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM dataset_reconciliation_jobs WHERE id=$1 AND workspace_id=$2")
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(pool)
        .await
}

pub async fn start_reconciliation_job(
    pool: &PgPool,
    job_id: Uuid,
) -> Result<Option<DatasetReconciliationJob>, sqlx::Error> {
    sqlx::query_as::<_, DatasetReconciliationJob>(
        "UPDATE dataset_reconciliation_jobs SET status='RUNNING', started_at=COALESCE(started_at,NOW()), error_message=NULL WHERE id=$1 AND status <> 'COMPLETED' RETURNING *"
    )
    .bind(job_id)
    .fetch_optional(pool)
    .await
}

pub async fn complete_reconciliation_job(
    pool: &PgPool,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE dataset_reconciliation_jobs SET status='COMPLETED',completed_at=NOW(),error_message=NULL WHERE id=$1"
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn find_reconciliation_job_by_id(
    pool: &PgPool,
    job_id: Uuid,
) -> Result<Option<DatasetReconciliationJob>, sqlx::Error> {
    sqlx::query_as::<_, DatasetReconciliationJob>(
        "SELECT * FROM dataset_reconciliation_jobs WHERE id=$1"
    )
    .bind(job_id)
    .fetch_optional(pool)
    .await
}
