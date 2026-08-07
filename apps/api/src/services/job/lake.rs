use sqlx::PgPool;
use uuid::Uuid;
use crate::models::LakeImportJob;

pub async fn create_lake_import_job(
    pool: &PgPool,
    id: Uuid,
    workspace_id: Uuid,
    workflow_id: String,
    raw_file_ids: Vec<Uuid>,
    table_names: std::collections::HashMap<Uuid, String>,
) -> Result<LakeImportJob, sqlx::Error> {
    sqlx::query_as::<_, LakeImportJob>(
        "INSERT INTO lake_import_jobs (id,workspace_id,workflow_id,raw_file_ids,table_names) VALUES ($1,$2,$3,$4,$5) RETURNING *"
    )
    .bind(id)
    .bind(workspace_id)
    .bind(workflow_id)
    .bind(serde_json::to_value(raw_file_ids).unwrap())
    .bind(serde_json::to_value(table_names).unwrap())
    .fetch_one(pool)
    .await
}

pub async fn fail_lake_import_job(
    pool: &PgPool,
    id: Uuid,
    error: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE lake_import_jobs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1"
    )
    .bind(id)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_lake_import_job(
    pool: &PgPool,
    workspace_id: Uuid,
    job_id: Uuid,
) -> Result<Option<LakeImportJob>, sqlx::Error> {
    sqlx::query_as::<_, LakeImportJob>(
        "SELECT * FROM lake_import_jobs WHERE id=$1 AND workspace_id=$2"
    )
    .bind(job_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

pub async fn start_lake_import_job(
    pool: &PgPool,
    job_id: Uuid,
) -> Result<Option<LakeImportJob>, sqlx::Error> {
    sqlx::query_as::<_, LakeImportJob>(
        "UPDATE lake_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), error_message = NULL WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
    )
    .bind(job_id)
    .fetch_optional(pool)
    .await
}

pub async fn complete_lake_import_job(
    pool: &PgPool,
    id: Uuid,
    created_table_ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE lake_import_jobs SET status='COMPLETED', created_table_ids=$2, completed_at=NOW(), error_message=NULL WHERE id=$1"
    )
    .bind(id)
    .bind(serde_json::to_value(created_table_ids).unwrap())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn find_lake_import_job_by_id(
    pool: &PgPool,
    job_id: Uuid,
) -> Result<Option<LakeImportJob>, sqlx::Error> {
    sqlx::query_as::<_, LakeImportJob>(
        "SELECT * FROM lake_import_jobs WHERE id=$1"
    )
    .bind(job_id)
    .fetch_optional(pool)
    .await
}
