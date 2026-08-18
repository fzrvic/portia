use crate::repositories::LakeImportJob;
use sqlx::PgPool;
use uuid::Uuid;

#[async_trait::async_trait]
pub trait LakeJobRepository: Send + Sync {
    async fn create_lake_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        workflow_id: String,
        raw_file_ids: Vec<Uuid>,
        table_names: std::collections::HashMap<Uuid, String>,
    ) -> Result<LakeImportJob, sqlx::Error>;
    async fn fail_lake_import_job(&self, id: Uuid, error: &str) -> Result<(), sqlx::Error>;
    async fn get_lake_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, sqlx::Error>;
    async fn start_lake_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, sqlx::Error>;
    async fn complete_lake_import_job(
        &self,
        id: Uuid,
        created_table_ids: &[Uuid],
    ) -> Result<(), sqlx::Error>;
    async fn find_lake_import_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, sqlx::Error>;
}

#[derive(Clone)]
pub struct PostgresLakeJobRepository {
    pool: PgPool,
}

impl PostgresLakeJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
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
        .fetch_one(&self.pool)
        .await
    }

    async fn fail_lake_import_job(&self, id: Uuid, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE lake_import_jobs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1"
        )
        .bind(id)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn get_lake_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, sqlx::Error> {
        sqlx::query_as::<_, LakeImportJob>(
            "SELECT * FROM lake_import_jobs WHERE id=$1 AND workspace_id=$2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn start_lake_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, sqlx::Error> {
        sqlx::query_as::<_, LakeImportJob>(
            "UPDATE lake_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), error_message = NULL WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn complete_lake_import_job(
        &self,
        id: Uuid,
        created_table_ids: &[Uuid],
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE lake_import_jobs SET status='COMPLETED', created_table_ids=$2, completed_at=NOW(), error_message=NULL WHERE id=$1"
        )
        .bind(id)
        .bind(serde_json::to_value(created_table_ids).unwrap())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn find_lake_import_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, sqlx::Error> {
        sqlx::query_as::<_, LakeImportJob>("SELECT * FROM lake_import_jobs WHERE id=$1")
            .bind(job_id)
            .fetch_optional(&self.pool)
            .await
    }
}
