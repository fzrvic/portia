use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct DbtMaterializationRun {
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

#[async_trait::async_trait]
pub trait DbtMaterializationRepository: Send + Sync {
    async fn create(
        &self,
        run_id: Uuid,
        workspace_id: Uuid,
        _project_id: Uuid,
        revision_id: Uuid,
        _model_id: Uuid,
        workflow_id: &str,
    ) -> Result<DbtMaterializationRun, sqlx::Error>;
    async fn find(
        &self,
        workspace_id: Uuid,
        run_id: Uuid,
    ) -> Result<Option<DbtMaterializationRun>, sqlx::Error>;
    async fn find_by_id(&self, run_id: Uuid) -> Result<Option<DbtMaterializationRun>, sqlx::Error>;
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<DbtMaterializationRun>, sqlx::Error>;
    async fn start(&self, run_id: Uuid) -> Result<Option<DbtMaterializationRun>, sqlx::Error>;
    async fn fail(&self, run_id: Uuid, error: &str) -> Result<(), sqlx::Error>;
    async fn cancel(&self, run_id: Uuid, reason: &str) -> Result<(), sqlx::Error>;
    async fn complete(
        &self,
        run_id: Uuid,
        relation_name: &str,
        target_database_path: &str,
        manifest_key: &str,
        run_results_key: &str,
        logs_key: &str,
    ) -> Result<(), sqlx::Error>;
    async fn list_expired_artifacts(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<DbtMaterializationRun>, sqlx::Error>;
    async fn mark_artifacts_purged(&self, run_id: Uuid) -> Result<(), sqlx::Error>;
}
#[derive(Clone)]
pub struct PostgresDbtMaterializationRepository {
    pool: PgPool,
}
impl PostgresDbtMaterializationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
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
    ) -> Result<DbtMaterializationRun, sqlx::Error> {
        match sqlx::query_as("INSERT INTO dbt_materialization_runs (id,workspace_id,project_id,revision_id,model_id,workflow_id) VALUES ($1,$2,$3,$4,$5,$6) RETURNING *")
            .bind(run_id)
            .bind(workspace_id)
            .bind(project_id)
            .bind(revision_id)
            .bind(model_id)
            .bind(workflow_id)
            .fetch_one(&self.pool)
            .await
        {
            Ok(run) => Ok(run),
            Err(error)
                if error
                    .as_database_error()
                    .is_some_and(|database_error| database_error.is_unique_violation()) => {
                sqlx::query_as("SELECT * FROM dbt_materialization_runs WHERE workspace_id=$1 AND status IN ('QUEUED','RUNNING') ORDER BY created_at DESC LIMIT 1")
                    .bind(workspace_id)
                    .fetch_one(&self.pool)
                    .await
            }
            Err(error) => Err(error),
        }
    }
    async fn find(
        &self,
        workspace_id: Uuid,
        run_id: Uuid,
    ) -> Result<Option<DbtMaterializationRun>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM dbt_materialization_runs WHERE workspace_id=$1 AND id=$2")
            .bind(workspace_id)
            .bind(run_id)
            .fetch_optional(&self.pool)
            .await
    }
    async fn find_by_id(&self, run_id: Uuid) -> Result<Option<DbtMaterializationRun>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM dbt_materialization_runs WHERE id=$1")
            .bind(run_id)
            .fetch_optional(&self.pool)
            .await
    }
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<DbtMaterializationRun>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM dbt_materialization_runs WHERE workspace_id=$1 ORDER BY created_at DESC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
    }
    async fn start(&self, run_id: Uuid) -> Result<Option<DbtMaterializationRun>, sqlx::Error> {
        sqlx::query_as("UPDATE dbt_materialization_runs SET status='RUNNING',started_at=COALESCE(started_at,NOW()),error_message=NULL WHERE id=$1 AND status='QUEUED' RETURNING *").bind(run_id).fetch_optional(&self.pool).await
    }
    async fn fail(&self, run_id: Uuid, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE dbt_materialization_runs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1").bind(run_id).bind(error).execute(&self.pool).await?;
        Ok(())
    }
    async fn cancel(&self, run_id: Uuid, reason: &str) -> Result<(), sqlx::Error> {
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
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE dbt_materialization_runs SET status='COMPLETED',relation_name=$2,target_database_path=$3,manifest_key=$4,run_results_key=$5,logs_key=$6,error_message=NULL,completed_at=NOW() WHERE id=$1")
            .bind(run_id).bind(relation_name).bind(target_database_path).bind(manifest_key).bind(run_results_key).bind(logs_key).execute(&self.pool).await?;
        Ok(())
    }
    async fn list_expired_artifacts(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<DbtMaterializationRun>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM dbt_materialization_runs WHERE status IN ('COMPLETED','FAILED','CANCELLED') AND completed_at < $1 AND artifacts_purged_at IS NULL ORDER BY completed_at ASC",
        )
        .bind(cutoff)
        .fetch_all(&self.pool)
        .await
    }
    async fn mark_artifacts_purged(&self, run_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE dbt_materialization_runs SET target_database_path=NULL,manifest_key=NULL,run_results_key=NULL,logs_key=NULL,artifacts_purged_at=NOW() WHERE id=$1 AND artifacts_purged_at IS NULL")
            .bind(run_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
