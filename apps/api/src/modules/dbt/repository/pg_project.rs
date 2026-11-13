use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use super::error::DbtRepositoryError;
use super::project::DbtProjectRepository;
use crate::modules::dbt::model::{
    DbtModel, DbtModelMutation, DbtModelMutationResult, DbtProject, DbtProjectName,
    DbtProjectRevision, RevisionStatus,
};

#[derive(sqlx::FromRow)]
struct DbtProjectRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub current_revision_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<DbtProjectRow> for DbtProject {
    fn from(row: DbtProjectRow) -> Self {
        let name = DbtProjectName::new(&row.name).unwrap_or_else(|_| {
            DbtProjectName::new("project").unwrap()
        });
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            name,
            description: row.description,
            current_revision_id: row.current_revision_id,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct DbtProjectRevisionRow {
    pub id: Uuid,
    pub project_id: Uuid,
    pub revision_number: i32,
    pub storage_prefix: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
    pub storage_purged_at: Option<DateTime<Utc>>,
}

impl From<DbtProjectRevisionRow> for DbtProjectRevision {
    fn from(row: DbtProjectRevisionRow) -> Self {
        let status = row
            .status
            .parse::<RevisionStatus>()
            .unwrap_or(RevisionStatus::Draft);
        Self {
            id: row.id,
            project_id: row.project_id,
            revision_number: row.revision_number,
            storage_prefix: row.storage_prefix,
            status,
            created_at: row.created_at,
            published_at: row.published_at,
            storage_purged_at: row.storage_purged_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct DbtModelRow {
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

impl From<DbtModelRow> for DbtModel {
    fn from(row: DbtModelRow) -> Self {
        Self {
            id: row.id,
            project_id: row.project_id,
            revision_id: row.revision_id,
            name: row.name,
            path: row.path,
            lake_table_name: row.lake_table_name,
            enabled: row.enabled,
            test_definitions: row.test_definitions,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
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
    ) -> Result<DbtProject, DbtRepositoryError> {
        let mut tx = self.pool.begin().await?;
        let project: DbtProjectRow = sqlx::query_as("INSERT INTO dbt_projects (id,workspace_id,name,description) VALUES ($1,$2,$3,$4) RETURNING *")
            .bind(project_id)
            .bind(workspace_id)
            .bind(name)
            .bind(description)
            .fetch_one(&mut *tx)
            .await?;
        let revision: DbtProjectRevisionRow = sqlx::query_as("INSERT INTO dbt_project_revisions (project_id,revision_number,storage_prefix,status,published_at) VALUES ($1,1,$2,'PUBLISHED',NOW()) RETURNING *")
            .bind(project.id)
            .bind(storage_prefix)
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query("UPDATE dbt_projects SET current_revision_id=$2,updated_at=NOW() WHERE id=$1")
            .bind(project.id)
            .bind(revision.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let mut project: DbtProject = project.into();
        project.current_revision_id = Some(revision.id);
        Ok(project)
    }

    async fn list_projects(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<DbtProject>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtProjectRow>(
            "SELECT * FROM dbt_projects WHERE workspace_id=$1 ORDER BY created_at DESC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map(|rows| rows.into_iter().map(Into::into).collect())
        .map_err(Into::into)
    }

    async fn find_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Option<DbtProject>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtProjectRow>(
            "SELECT * FROM dbt_projects WHERE workspace_id=$1 AND id=$2",
        )
        .bind(workspace_id)
        .bind(project_id)
        .fetch_optional(&self.pool)
        .await
        .map(|opt| opt.map(Into::into))
        .map_err(Into::into)
    }

    async fn update_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<DbtProject>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtProjectRow>("UPDATE dbt_projects SET name=$3,description=$4,updated_at=NOW() WHERE workspace_id=$1 AND id=$2 RETURNING *")
            .bind(workspace_id)
            .bind(project_id)
            .bind(name)
            .bind(description)
            .fetch_optional(&self.pool)
            .await
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    async fn delete_project(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<bool, DbtRepositoryError> {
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
    ) -> Result<bool, DbtRepositoryError> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM dbt_materialization_runs WHERE workspace_id=$1 AND project_id=$2 AND status IN ('QUEUED','RUNNING'))",
        )
        .bind(workspace_id)
        .bind(project_id)
        .fetch_one(&self.pool)
        .await
        .map_err(Into::into)
    }

    async fn create_model(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
        name: &str,
        path: &str,
        lake_table_name: &str,
        test_definitions: &Value,
    ) -> Result<DbtModel, DbtRepositoryError> {
        sqlx::query_as::<_, DbtModelRow>("INSERT INTO dbt_models (project_id,revision_id,name,path,lake_table_name,test_definitions) VALUES ($1,$2,$3,$4,$5,$6) RETURNING *")
            .bind(project_id)
            .bind(revision_id)
            .bind(name)
            .bind(path)
            .bind(lake_table_name)
            .bind(test_definitions)
            .fetch_one(&self.pool)
            .await
            .map(Into::into)
            .map_err(Into::into)
    }

    async fn list_models(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Vec<DbtModel>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtModelRow>("SELECT m.* FROM dbt_models m JOIN dbt_projects p ON p.id=m.project_id WHERE p.workspace_id=$1 AND m.project_id=$2 ORDER BY m.created_at DESC")
            .bind(workspace_id)
            .bind(project_id)
            .fetch_all(&self.pool)
            .await
            .map(|rows| rows.into_iter().map(Into::into).collect())
            .map_err(Into::into)
    }

    async fn find_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<Option<DbtModel>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtModelRow>("SELECT m.* FROM dbt_models m JOIN dbt_projects p ON p.id=m.project_id WHERE p.workspace_id=$1 AND m.project_id=$2 AND m.id=$3")
            .bind(workspace_id)
            .bind(project_id)
            .bind(model_id)
            .fetch_optional(&self.pool)
            .await
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    async fn delete_model(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<bool, DbtRepositoryError> {
        Ok(sqlx::query("DELETE FROM dbt_models m USING dbt_projects p WHERE m.project_id=p.id AND p.workspace_id=$1 AND m.project_id=$2 AND m.id=$3").bind(workspace_id).bind(project_id).bind(model_id).execute(&self.pool).await?.rows_affected() == 1)
    }

    async fn has_active_materialization(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
    ) -> Result<bool, DbtRepositoryError> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM dbt_materialization_runs WHERE workspace_id=$1 AND project_id=$2 AND model_id=$3 AND status IN ('QUEUED','RUNNING'))",
        )
        .bind(workspace_id)
        .bind(project_id)
        .bind(model_id)
        .fetch_one(&self.pool)
        .await
        .map_err(Into::into)
    }

    async fn current_revision(
        &self,
        project_id: Uuid,
    ) -> Result<Option<DbtProjectRevision>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtProjectRevisionRow>("SELECT r.* FROM dbt_project_revisions r JOIN dbt_projects p ON p.current_revision_id=r.id WHERE p.id=$1")
            .bind(project_id)
            .fetch_optional(&self.pool)
            .await
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    async fn list_revisions(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
    ) -> Result<Vec<DbtProjectRevision>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtProjectRevisionRow>("SELECT r.* FROM dbt_project_revisions r JOIN dbt_projects p ON p.id=r.project_id WHERE p.workspace_id=$1 AND r.project_id=$2 ORDER BY r.revision_number DESC")
            .bind(workspace_id)
            .bind(project_id)
            .fetch_all(&self.pool)
            .await
            .map(|rows| rows.into_iter().map(Into::into).collect())
            .map_err(Into::into)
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
    ) -> Result<Option<DbtModel>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtModelRow>("UPDATE dbt_models SET revision_id=$3,name=$4,path=$5,lake_table_name=$6,test_definitions=$7,updated_at=NOW() WHERE project_id=$1 AND id=$2 RETURNING *")
            .bind(project_id)
            .bind(model_id)
            .bind(revision_id)
            .bind(name)
            .bind(path)
            .bind(lake_table_name)
            .bind(test_definitions)
            .fetch_optional(&self.pool)
            .await
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    async fn create_draft_revision(
        &self,
        revision_id: Uuid,
        project_id: Uuid,
        storage_prefix: &str,
    ) -> Result<DbtProjectRevision, DbtRepositoryError> {
        sqlx::query_as::<_, DbtProjectRevisionRow>("INSERT INTO dbt_project_revisions (id,project_id,revision_number,storage_prefix,status) SELECT $1,$2,COALESCE(MAX(revision_number),0)+1,$3,'DRAFT' FROM dbt_project_revisions WHERE project_id=$2 RETURNING *")
            .bind(revision_id)
            .bind(project_id)
            .bind(storage_prefix)
            .fetch_one(&self.pool)
            .await
            .map(Into::into)
            .map_err(Into::into)
    }

    async fn publish_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), DbtRepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE dbt_project_revisions SET status='PUBLISHED',published_at=NOW() WHERE id=$1 AND project_id=$2").bind(revision_id).bind(project_id).execute(&mut *tx).await?;
        sqlx::query("UPDATE dbt_projects SET current_revision_id=$2,updated_at=NOW() WHERE id=$1")
            .bind(project_id)
            .bind(revision_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await.map_err(Into::into)
    }

    async fn move_models_to_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), DbtRepositoryError> {
        sqlx::query("UPDATE dbt_models SET revision_id=$2,updated_at=NOW() WHERE project_id=$1")
            .bind(project_id)
            .bind(revision_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn apply_model_mutation_and_publish_revision(
        &self,
        workspace_id: Uuid,
        project_id: Uuid,
        draft_revision_id: Uuid,
        mutation: DbtModelMutation,
    ) -> Result<DbtModelMutationResult, DbtRepositoryError> {
        let mut tx = self.pool.begin().await?;
        let result = match mutation {
            DbtModelMutation::Create {
                name,
                path,
                lake_table_name,
                test_definitions,
            } => {
                let row: DbtModelRow = sqlx::query_as(
                    "INSERT INTO dbt_models (project_id,revision_id,name,path,lake_table_name,test_definitions) VALUES ($1,$2,$3,$4,$5,$6) RETURNING *"
                )
                .bind(project_id)
                .bind(draft_revision_id)
                .bind(name)
                .bind(path)
                .bind(lake_table_name)
                .bind(test_definitions)
                .fetch_one(&mut *tx)
                .await?;
                publish_model_revision(&mut tx, project_id, draft_revision_id).await?;
                DbtModelMutationResult::Created(row.into())
            }
            DbtModelMutation::Update {
                model_id,
                name,
                path,
                lake_table_name,
                test_definitions,
            } => {
                let row: Option<DbtModelRow> = sqlx::query_as(
                    "UPDATE dbt_models SET revision_id=$3,name=$4,path=$5,lake_table_name=$6,test_definitions=$7,updated_at=NOW() WHERE project_id=$1 AND id=$2 RETURNING *"
                )
                .bind(project_id)
                .bind(model_id)
                .bind(draft_revision_id)
                .bind(name)
                .bind(path)
                .bind(lake_table_name)
                .bind(test_definitions)
                .fetch_optional(&mut *tx)
                .await?;
                if row.is_some() {
                    publish_model_revision(&mut tx, project_id, draft_revision_id).await?;
                }
                DbtModelMutationResult::Updated(row.map(Into::into))
            }
            DbtModelMutation::Delete { model_id } => {
                let deleted = sqlx::query(
                    "DELETE FROM dbt_models m USING dbt_projects p WHERE m.project_id=p.id AND p.workspace_id=$1 AND m.project_id=$2 AND m.id=$3"
                )
                .bind(workspace_id)
                .bind(project_id)
                .bind(model_id)
                .execute(&mut *tx)
                .await?
                .rows_affected() == 1;

                if deleted {
                    publish_model_revision(&mut tx, project_id, draft_revision_id).await?;
                }
                DbtModelMutationResult::Deleted(deleted)
            }
        };
        tx.commit().await?;
        Ok(result)
    }

    async fn discard_draft_revision(
        &self,
        project_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), DbtRepositoryError> {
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
    ) -> Result<Vec<DbtProjectRevision>, DbtRepositoryError> {
        sqlx::query_as::<_, DbtProjectRevisionRow>(
            "SELECT r.* FROM dbt_project_revisions r JOIN dbt_projects p ON p.id=r.project_id WHERE r.storage_purged_at IS NULL AND p.current_revision_id IS DISTINCT FROM r.id AND ((r.status='PUBLISHED' AND r.published_at < $1) OR (r.status='DRAFT' AND r.created_at < $1)) ORDER BY COALESCE(r.published_at, r.created_at) ASC",
        )
        .bind(cutoff)
        .fetch_all(&self.pool)
        .await
        .map(|rows| rows.into_iter().map(Into::into).collect())
        .map_err(Into::into)
    }

    async fn mark_revision_storage_purged(
        &self,
        revision_id: Uuid,
    ) -> Result<(), DbtRepositoryError> {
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

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{
        DbtModel, DbtModelRow, DbtProject, DbtProjectRevision, DbtProjectRevisionRow, DbtProjectRow,
    };

    #[test]
    fn project_row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let created_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 0, 0).unwrap();
        let updated_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 5, 0).unwrap();

        let row_with_nulls = DbtProjectRow {
            id,
            workspace_id,
            name: "analytics".to_string(),
            description: None,
            current_revision_id: None,
            created_at,
            updated_at,
        };

        let project: DbtProject = row_with_nulls.into();
        assert_eq!(project.id, id);
        assert_eq!(project.workspace_id, workspace_id);
        assert_eq!(project.name.as_str(), "analytics");
        assert!(project.description.is_none());
        assert!(project.current_revision_id.is_none());
        assert_eq!(project.created_at, created_at);
        assert_eq!(project.updated_at, updated_at);

        let rev_id = Uuid::new_v4();
        let row_populated = DbtProjectRow {
            id,
            workspace_id,
            name: "analytics".to_string(),
            description: Some("Data warehouse models".to_string()),
            current_revision_id: Some(rev_id),
            created_at,
            updated_at,
        };

        let project_populated: DbtProject = row_populated.into();
        assert_eq!(
            project_populated.description.as_deref(),
            Some("Data warehouse models")
        );
        assert_eq!(project_populated.current_revision_id, Some(rev_id));
    }

    #[test]
    fn project_revision_row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let project_id = Uuid::new_v4();
        let created_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 0, 0).unwrap();

        let row_with_nulls = DbtProjectRevisionRow {
            id,
            project_id,
            revision_number: 1,
            storage_prefix: "dbt/rev1".to_string(),
            status: "DRAFT".to_string(),
            created_at,
            published_at: None,
            storage_purged_at: None,
        };

        let revision: DbtProjectRevision = row_with_nulls.into();
        assert_eq!(revision.id, id);
        assert_eq!(revision.project_id, project_id);
        assert_eq!(revision.revision_number, 1);
        assert_eq!(revision.storage_prefix, "dbt/rev1");
        assert_eq!(revision.status, crate::modules::dbt::model::RevisionStatus::Draft);
        assert_eq!(revision.created_at, created_at);
        assert!(revision.published_at.is_none());
        assert!(revision.storage_purged_at.is_none());

        let published_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 10, 0).unwrap();
        let purged_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 20, 0).unwrap();

        let row_populated = DbtProjectRevisionRow {
            id,
            project_id,
            revision_number: 2,
            storage_prefix: "dbt/rev2".to_string(),
            status: "PUBLISHED".to_string(),
            created_at,
            published_at: Some(published_at),
            storage_purged_at: Some(purged_at),
        };

        let revision_populated: DbtProjectRevision = row_populated.into();
        assert_eq!(revision_populated.published_at, Some(published_at));
        assert_eq!(revision_populated.storage_purged_at, Some(purged_at));
    }

    #[test]
    fn model_row_mapping_maps_all_fields_with_nulls_and_json() {
        let id = Uuid::new_v4();
        let project_id = Uuid::new_v4();
        let created_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 0, 0).unwrap();
        let updated_at = Utc.with_ymd_and_hms(2026, 8, 28, 10, 5, 0).unwrap();
        let test_defs = serde_json::json!([{"type": "not_null"}]);

        let row_with_nulls = DbtModelRow {
            id,
            project_id,
            revision_id: None,
            name: "customers".to_string(),
            path: "models/customers.sql".to_string(),
            lake_table_name: "customers".to_string(),
            enabled: true,
            test_definitions: test_defs.clone(),
            created_at,
            updated_at,
        };

        let model: DbtModel = row_with_nulls.into();
        assert_eq!(model.id, id);
        assert_eq!(model.project_id, project_id);
        assert!(model.revision_id.is_none());
        assert_eq!(model.name, "customers");
        assert_eq!(model.path, "models/customers.sql");
        assert_eq!(model.lake_table_name, "customers");
        assert!(model.enabled);
        assert_eq!(model.test_definitions, test_defs);
        assert_eq!(model.created_at, created_at);
        assert_eq!(model.updated_at, updated_at);

        let rev_id = Uuid::new_v4();
        let row_populated = DbtModelRow {
            id,
            project_id,
            revision_id: Some(rev_id),
            name: "customers".to_string(),
            path: "models/customers.sql".to_string(),
            lake_table_name: "customers".to_string(),
            enabled: false,
            test_definitions: serde_json::json!([]),
            created_at,
            updated_at,
        };

        let model_populated: DbtModel = row_populated.into();
        assert_eq!(model_populated.revision_id, Some(rev_id));
        assert!(!model_populated.enabled);
    }
}
