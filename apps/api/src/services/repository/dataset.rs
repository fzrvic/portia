use sqlx::PgPool;
use uuid::Uuid;
use crate::models::RepositoryDataset;

pub fn validate_repository_dataset_name(name: &str) -> Result<String, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        Err("Repository dataset name is required".to_string())
    } else if name.len() > 255 {
        Err("Repository dataset name must be 255 characters or shorter".to_string())
    } else {
        Ok(name)
    }
}

#[async_trait::async_trait]
pub trait RepositoryDatasetRepository: Send + Sync {
    async fn list_repository_datasets(&self, workspace_id: Uuid) -> Result<Vec<RepositoryDataset>, sqlx::Error>;
    async fn find_repository_dataset_with_tables(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<Option<RepositoryDataset>, sqlx::Error>;
    async fn repository_dataset_name_exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, sqlx::Error>;
    async fn create_repository_dataset(&self, id: Uuid, workspace_id: Uuid, name: String, description: Option<String>, lake_table_ids: Vec<Uuid>) -> Result<RepositoryDataset, sqlx::Error>;
    async fn update_repository_dataset(&self, workspace_id: Uuid, dataset_id: Uuid, description: Option<String>, lake_table_ids: Vec<Uuid>) -> Result<RepositoryDataset, sqlx::Error>;
    async fn delete_repository_dataset(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<(), sqlx::Error>;
}

#[derive(Clone)]
pub struct PostgresRepositoryDatasetRepository {
    pool: PgPool,
}

impl PostgresRepositoryDatasetRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl RepositoryDatasetRepository for PostgresRepositoryDatasetRepository {
    async fn list_repository_datasets(&self, workspace_id: Uuid) -> Result<Vec<RepositoryDataset>, sqlx::Error> {
        sqlx::query_as("SELECT d.id,d.workspace_id,d.name,d.description,COALESCE(array_agg(dt.lake_table_id ORDER BY lt.name) FILTER (WHERE dt.lake_table_id IS NOT NULL), ARRAY[]::uuid[]) AS table_ids,d.created_at FROM repository_datasets d LEFT JOIN repository_dataset_tables dt ON dt.dataset_id=d.id LEFT JOIN lake_tables lt ON lt.id=dt.lake_table_id WHERE d.workspace_id=$1 GROUP BY d.id ORDER BY d.created_at DESC")
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
    }

    async fn find_repository_dataset_with_tables(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
    ) -> Result<Option<RepositoryDataset>, sqlx::Error> {
        sqlx::query_as("SELECT d.id,d.workspace_id,d.name,d.description,COALESCE(array_agg(dt.lake_table_id) FILTER (WHERE dt.lake_table_id IS NOT NULL),ARRAY[]::uuid[]) table_ids,d.created_at FROM repository_datasets d LEFT JOIN repository_dataset_tables dt ON dt.dataset_id=d.id WHERE d.id=$1 AND d.workspace_id=$2 GROUP BY d.id")
            .bind(dataset_id)
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await
    }

    async fn repository_dataset_name_exists(
        &self,
        workspace_id: Uuid,
        name: &str,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM repository_datasets WHERE workspace_id = $1 AND name = $2)")
            .bind(workspace_id)
            .bind(name)
            .fetch_one(&self.pool)
            .await
    }

    async fn create_repository_dataset(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<RepositoryDataset, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let dataset = sqlx::query_as::<_, RepositoryDataset>(
            "INSERT INTO repository_datasets (id, workspace_id, name, description) VALUES ($1, $2, $3, $4) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(&name)
        .bind(description)
        .fetch_one(&mut *tx)
        .await?;

        for table_id in &lake_table_ids {
            sqlx::query(
                "INSERT INTO repository_dataset_tables (dataset_id, lake_table_id) VALUES ($1, $2)"
            )
            .bind(id)
            .bind(table_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;

        Ok(RepositoryDataset {
            id,
            workspace_id,
            name,
            description: dataset.description,
            table_ids: lake_table_ids,
            created_at: dataset.created_at,
        })
    }

    async fn update_repository_dataset(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<RepositoryDataset, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let dataset = sqlx::query_as::<_, RepositoryDataset>(
            "UPDATE repository_datasets SET description = $3 WHERE id = $1 AND workspace_id = $2 RETURNING *"
        )
        .bind(dataset_id)
        .bind(workspace_id)
        .bind(description)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query("DELETE FROM repository_dataset_tables WHERE dataset_id = $1")
            .bind(dataset_id)
            .execute(&mut *tx)
            .await?;

        for table_id in &lake_table_ids {
            sqlx::query(
                "INSERT INTO repository_dataset_tables (dataset_id, lake_table_id) VALUES ($1, $2)"
            )
            .bind(dataset_id)
            .bind(table_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;

        Ok(RepositoryDataset {
            id: dataset_id,
            workspace_id,
            name: dataset.name,
            description: dataset.description,
            table_ids: lake_table_ids,
            created_at: dataset.created_at,
        })
    }

    async fn delete_repository_dataset(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM repository_dataset_tables WHERE dataset_id = $1")
            .bind(dataset_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM repository_datasets WHERE id = $1 AND workspace_id = $2")
            .bind(dataset_id)
            .bind(workspace_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::validate_repository_dataset_name;
    #[test]
    fn validates_repository_dataset_name_inputs() {
        assert!(validate_repository_dataset_name("").is_err());
        assert!(validate_repository_dataset_name(&"a".repeat(256)).is_err());
        assert_eq!(
            validate_repository_dataset_name(" marketing_campaign ").unwrap(),
            "marketing_campaign"
        );
    }
}
