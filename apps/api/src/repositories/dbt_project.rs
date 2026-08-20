use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct DbtProject {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub current_revision_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct DbtProjectRevision {
    pub id: Uuid,
    pub project_id: Uuid,
    pub revision_number: i32,
    pub storage_prefix: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
    pub storage_purged_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct DbtModel {
    pub id: Uuid,
    pub project_id: Uuid,
    pub revision_id: Option<Uuid>,
    pub name: String,
    pub path: String,
    pub lake_table_name: String,
    pub enabled: bool,
    pub test_definitions: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[async_trait::async_trait]
pub trait DbtProjectRepository: Send + Sync {
    async fn create_project(
        &self,
        project_id: Uuid,
        workspace_id: Uuid,
        name: &str,
        description: Option<&str>,
        storage_prefix: &str,
    ) -> Result<DbtProject, sqlx::Error>;
    async fn list_projects(&self, workspace_id: Uuid) -> Result<Vec<DbtProject>, sqlx::Error>;
    async fn find_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Option<DbtProject>, sqlx::Error>;
    async fn update_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<DbtProject>, sqlx::Error>;
    async fn delete_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<bool, sqlx::Error>;
    async fn project_has_active_materialization(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<bool, sqlx::Error>;
    async fn create_model(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<DbtModel, sqlx::Error>;
    async fn list_models(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Vec<DbtModel>, sqlx::Error>;
    async fn find_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<Option<DbtModel>, sqlx::Error>;
    async fn delete_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<bool, sqlx::Error>;
    async fn has_active_materialization(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<bool, sqlx::Error>;
    async fn current_revision(
        &self,
        project_id: Uuid,
    ) -> Result<Option<DbtProjectRevision>, sqlx::Error>;
    async fn list_revisions(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Vec<DbtProjectRevision>, sqlx::Error>;
    async fn update_model(
        &self,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<Option<DbtModel>, sqlx::Error>;
    async fn create_draft_revision(
        &self,
        revision_id: Uuid,
        project_id: Uuid,
        storage_prefix: &str,
    ) -> Result<DbtProjectRevision, sqlx::Error>;
    async fn publish_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), sqlx::Error>;
    async fn move_models_to_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), sqlx::Error>;
    /// Applies a model mutation and makes its already-written draft revision current in
    /// one database transaction. This prevents the database from observing a partial
    /// publication when a later query fails.
    async fn create_and_publish_model(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<DbtModel, sqlx::Error>;
    async fn update_and_publish_model(
        &self,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<Option<DbtModel>, sqlx::Error>;
    async fn delete_and_publish_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
    ) -> Result<bool, sqlx::Error>;
    /// Deletes an unreferenced draft revision after its storage copy failed or its
    /// transactional publication was rolled back.
    async fn discard_draft_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), sqlx::Error>;
    async fn list_expired_revision_storage(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<DbtProjectRevision>, sqlx::Error>;
    async fn mark_revision_storage_purged(&self, revision_id: Uuid) -> Result<(), sqlx::Error>;
}

#[derive(Clone)]
pub struct PostgresDbtProjectRepository {
    pool: PgPool,
}
impl PostgresDbtProjectRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl DbtProjectRepository for PostgresDbtProjectRepository {
    async fn create_project(
        &self,
        project_id: Uuid,
        workspace_id: Uuid,
        name: &str,
        description: Option<&str>,
        storage_prefix: &str,
    ) -> Result<DbtProject, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let project: DbtProject = sqlx::query_as("INSERT INTO dbt_projects (id,workspace_id,name,description) VALUES ($1,$2,$3,$4) RETURNING *").bind(project_id).bind(workspace_id).bind(name).bind(description).fetch_one(&mut *tx).await?;
        let revision: DbtProjectRevision = sqlx::query_as("INSERT INTO dbt_project_revisions (project_id,revision_number,storage_prefix,status,published_at) VALUES ($1,1,$2,'PUBLISHED',NOW()) RETURNING *").bind(project.id).bind(storage_prefix).fetch_one(&mut *tx).await?;
        sqlx::query("UPDATE dbt_projects SET current_revision_id=$2,updated_at=NOW() WHERE id=$1")
            .bind(project.id)
            .bind(revision.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(DbtProject {
            current_revision_id: Some(revision.id),
            ..project
        })
    }
    async fn list_projects(&self, workspace_id: Uuid) -> Result<Vec<DbtProject>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM dbt_projects WHERE workspace_id=$1 ORDER BY created_at DESC")
            .bind(workspace_id)
            .fetch_all(&self.pool)
            .await
    }
    async fn find_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Option<DbtProject>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM dbt_projects WHERE workspace_id=$1 AND id=$2")
            .bind(workspace_id)
            .bind(project_id)
            .fetch_optional(&self.pool)
            .await
    }
    async fn update_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<DbtProject>, sqlx::Error> {
        sqlx::query_as("UPDATE dbt_projects SET name=$3,description=$4,updated_at=NOW() WHERE workspace_id=$1 AND id=$2 RETURNING *")
            .bind(workspace_id)
            .bind(project_id)
            .bind(name)
            .bind(description)
            .fetch_optional(&self.pool)
            .await
    }
    async fn delete_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        Ok(
            sqlx::query("DELETE FROM dbt_projects WHERE workspace_id=$1 AND id=$2")
                .bind(workspace_id)
                .bind(project_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                == 1,
        )
    }
    async fn project_has_active_materialization(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM dbt_materialization_runs WHERE workspace_id=$1 AND project_id=$2 AND status IN ('QUEUED','RUNNING'))",
        )
        .bind(workspace_id)
        .bind(project_id)
        .fetch_one(&self.pool)
        .await
    }
    async fn create_model(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<DbtModel, sqlx::Error> {
        sqlx::query_as("INSERT INTO dbt_models (project_id,revision_id,name,path,lake_table_name,test_definitions) VALUES ($1,$2,$3,$4,$5,$6) RETURNING *").bind(project_id).bind(revision_id).bind(name).bind(path).bind(lake_table_name).bind(test_definitions).fetch_one(&self.pool).await
    }
    async fn list_models(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Vec<DbtModel>, sqlx::Error> {
        sqlx::query_as("SELECT m.* FROM dbt_models m JOIN dbt_projects p ON p.id=m.project_id WHERE p.workspace_id=$1 AND m.project_id=$2 ORDER BY m.created_at DESC").bind(workspace_id).bind(project_id).fetch_all(&self.pool).await
    }
    async fn find_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<Option<DbtModel>, sqlx::Error> {
        sqlx::query_as("SELECT m.* FROM dbt_models m JOIN dbt_projects p ON p.id=m.project_id WHERE p.workspace_id=$1 AND m.project_id=$2 AND m.id=$3").bind(workspace_id).bind(project_id).bind(model_id).fetch_optional(&self.pool).await
    }
    async fn delete_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        Ok(sqlx::query("DELETE FROM dbt_models m USING dbt_projects p WHERE m.project_id=p.id AND p.workspace_id=$1 AND m.project_id=$2 AND m.id=$3").bind(workspace_id).bind(project_id).bind(model_id).execute(&self.pool).await?.rows_affected() == 1)
    }
    async fn has_active_materialization(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM dbt_materialization_runs WHERE workspace_id=$1 AND project_id=$2 AND model_id=$3 AND status IN ('QUEUED','RUNNING'))",
        )
        .bind(workspace_id)
        .bind(project_id)
        .bind(model_id)
        .fetch_one(&self.pool)
        .await
    }
    async fn current_revision(
        &self,
        project_id: Uuid,
    ) -> Result<Option<DbtProjectRevision>, sqlx::Error> {
        sqlx::query_as("SELECT r.* FROM dbt_project_revisions r JOIN dbt_projects p ON p.current_revision_id=r.id WHERE p.id=$1").bind(project_id).fetch_optional(&self.pool).await
    }
    async fn list_revisions(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Vec<DbtProjectRevision>, sqlx::Error> {
        sqlx::query_as("SELECT r.* FROM dbt_project_revisions r JOIN dbt_projects p ON p.id=r.project_id WHERE p.workspace_id=$1 AND r.project_id=$2 ORDER BY r.revision_number DESC")
            .bind(workspace_id)
            .bind(project_id)
            .fetch_all(&self.pool)
            .await
    }
    async fn update_model(
        &self,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<Option<DbtModel>, sqlx::Error> {
        sqlx::query_as("UPDATE dbt_models SET revision_id=$3,name=$4,path=$5,lake_table_name=$6,test_definitions=$7,updated_at=NOW() WHERE project_id=$1 AND id=$2 RETURNING *")
            .bind(project_id).bind(model_id).bind(revision_id).bind(name).bind(path).bind(lake_table_name).bind(test_definitions).fetch_optional(&self.pool).await
    }
    async fn create_draft_revision(
        &self,
        revision_id: Uuid,
        project_id: Uuid,
        storage_prefix: &str,
    ) -> Result<DbtProjectRevision, sqlx::Error> {
        sqlx::query_as("INSERT INTO dbt_project_revisions (id,project_id,revision_number,storage_prefix,status) SELECT $1,$2,COALESCE(MAX(revision_number),0)+1,$3,'DRAFT' FROM dbt_project_revisions WHERE project_id=$2 RETURNING *")
            .bind(revision_id).bind(project_id).bind(storage_prefix).fetch_one(&self.pool).await
    }
    async fn publish_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE dbt_project_revisions SET status='PUBLISHED',published_at=NOW() WHERE id=$1 AND project_id=$2").bind(revision_id).bind(project_id).execute(&mut *tx).await?;
        sqlx::query("UPDATE dbt_projects SET current_revision_id=$2,updated_at=NOW() WHERE id=$1")
            .bind(project_id)
            .bind(revision_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }
    async fn move_models_to_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE dbt_models SET revision_id=$2,updated_at=NOW() WHERE project_id=$1")
            .bind(project_id)
            .bind(revision_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
    async fn create_and_publish_model(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<DbtModel, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let model: DbtModel = sqlx::query_as("INSERT INTO dbt_models (project_id,revision_id,name,path,lake_table_name,test_definitions) VALUES ($1,$2,$3,$4,$5,$6) RETURNING *")
            .bind(project_id).bind(revision_id).bind(name).bind(path).bind(lake_table_name).bind(test_definitions)
            .fetch_one(&mut *tx).await?;
        publish_model_revision(&mut tx, project_id, revision_id).await?;
        tx.commit().await?;
        Ok(model)
    }
    async fn update_and_publish_model(
        &self,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<Option<DbtModel>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let model: Option<DbtModel> = sqlx::query_as("UPDATE dbt_models SET revision_id=$3,name=$4,path=$5,lake_table_name=$6,test_definitions=$7,updated_at=NOW() WHERE project_id=$1 AND id=$2 RETURNING *")
            .bind(project_id).bind(model_id).bind(revision_id).bind(name).bind(path).bind(lake_table_name).bind(test_definitions)
            .fetch_optional(&mut *tx).await?;
        if model.is_some() {
            publish_model_revision(&mut tx, project_id, revision_id).await?;
        }
        tx.commit().await?;
        Ok(model)
    }
    async fn delete_and_publish_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query("DELETE FROM dbt_models m USING dbt_projects p WHERE m.project_id=p.id AND p.workspace_id=$1 AND m.project_id=$2 AND m.id=$3")
            .bind(workspace_id).bind(project_id).bind(model_id).execute(&mut *tx).await?.rows_affected() == 1;
        if deleted {
            publish_model_revision(&mut tx, project_id, revision_id).await?;
        }
        tx.commit().await?;
        Ok(deleted)
    }
    async fn discard_draft_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "DELETE FROM dbt_project_revisions WHERE id=$1 AND project_id=$2 AND status='DRAFT'",
        )
        .bind(revision_id)
        .bind(project_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
    async fn list_expired_revision_storage(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<DbtProjectRevision>, sqlx::Error> {
        sqlx::query_as(
            "SELECT r.* FROM dbt_project_revisions r JOIN dbt_projects p ON p.id=r.project_id WHERE r.storage_purged_at IS NULL AND p.current_revision_id IS DISTINCT FROM r.id AND ((r.status='PUBLISHED' AND r.published_at < $1) OR (r.status='DRAFT' AND r.created_at < $1)) ORDER BY COALESCE(r.published_at, r.created_at) ASC",
        )
        .bind(cutoff)
        .fetch_all(&self.pool)
        .await
    }
    async fn mark_revision_storage_purged(&self, revision_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE dbt_project_revisions SET storage_purged_at=NOW() WHERE id=$1 AND storage_purged_at IS NULL")
            .bind(revision_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

async fn publish_model_revision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    project_id: Uuid,
    revision_id: Uuid,
) -> Result<(), sqlx::Error> {
    let updated =
        sqlx::query("UPDATE dbt_models SET revision_id=$2,updated_at=NOW() WHERE project_id=$1")
            .bind(project_id)
            .bind(revision_id)
            .execute(&mut **tx)
            .await?;
    // A project may legitimately have zero models after deleting its last one, so
    // rows_affected is intentionally not used as a validity check here.
    let _ = updated;
    let published = sqlx::query("UPDATE dbt_project_revisions SET status='PUBLISHED',published_at=NOW() WHERE id=$1 AND project_id=$2 AND status='DRAFT'")
        .bind(revision_id)
        .bind(project_id)
        .execute(&mut **tx)
        .await?;
    if published.rows_affected() != 1 {
        return Err(sqlx::Error::RowNotFound);
    }
    let project =
        sqlx::query("UPDATE dbt_projects SET current_revision_id=$2,updated_at=NOW() WHERE id=$1")
            .bind(project_id)
            .bind(revision_id)
            .execute(&mut **tx)
            .await?;
    if project.rows_affected() != 1 {
        return Err(sqlx::Error::RowNotFound);
    }
    Ok(())
}
