use sqlx::PgPool;
use uuid::Uuid;

use crate::repositories::Dataset;

#[async_trait::async_trait]
pub trait DatasetRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Dataset>, sqlx::Error>;
    async fn find(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
    ) -> Result<Option<Dataset>, sqlx::Error>;
    async fn exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, sqlx::Error>;
    async fn create(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, sqlx::Error>;
    async fn update(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, sqlx::Error>;
    async fn delete(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<(), sqlx::Error>;
}

#[derive(Clone)]
pub struct PostgresDatasetRepository {
    pool: PgPool,
}

impl PostgresDatasetRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl DatasetRepository for PostgresDatasetRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Dataset>, sqlx::Error> {
        sqlx::query_as("SELECT d.id,d.workspace_id,d.name,d.description,COALESCE(array_agg(dt.lake_table_id ORDER BY lt.name) FILTER (WHERE dt.lake_table_id IS NOT NULL), ARRAY[]::uuid[]) AS table_ids,d.created_at FROM datasets d LEFT JOIN dataset_tables dt ON dt.dataset_id=d.id LEFT JOIN lake_tables lt ON lt.id=dt.lake_table_id WHERE d.workspace_id=$1 GROUP BY d.id ORDER BY d.created_at DESC")
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
    ) -> Result<Option<Dataset>, sqlx::Error> {
        sqlx::query_as("SELECT d.id,d.workspace_id,d.name,d.description,COALESCE(array_agg(dt.lake_table_id) FILTER (WHERE dt.lake_table_id IS NOT NULL),ARRAY[]::uuid[]) table_ids,d.created_at FROM datasets d LEFT JOIN dataset_tables dt ON dt.dataset_id=d.id WHERE d.id=$1 AND d.workspace_id=$2 GROUP BY d.id")
            .bind(dataset_id)
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await
    }

    async fn exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM datasets WHERE workspace_id = $1 AND name = $2)",
        )
        .bind(workspace_id)
        .bind(name)
        .fetch_one(&self.pool)
        .await
    }

    async fn create(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let dataset = sqlx::query_as::<_, Dataset>(
            "INSERT INTO datasets (id, workspace_id, name, description) VALUES ($1, $2, $3, $4) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(&name)
        .bind(description)
        .fetch_one(&mut *tx)
        .await?;

        for table_id in &lake_table_ids {
            sqlx::query("INSERT INTO dataset_tables (dataset_id, lake_table_id) VALUES ($1, $2)")
                .bind(id)
                .bind(table_id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "INSERT INTO lake_change_outbox (workspace_id,lake_table_id,change_type,producer_type,producer_id) VALUES ($1,NULL,'DATASET_MEMBERSHIP_CHANGED','DATASET',$2)",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        Ok(Dataset {
            id,
            workspace_id,
            name,
            description: dataset.description,
            table_ids: lake_table_ids,
            created_at: dataset.created_at,
        })
    }

    async fn update(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let dataset = sqlx::query_as::<_, Dataset>(
            "UPDATE datasets SET description = $3 WHERE id = $1 AND workspace_id = $2 RETURNING *",
        )
        .bind(dataset_id)
        .bind(workspace_id)
        .bind(description)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query("DELETE FROM dataset_tables WHERE dataset_id = $1")
            .bind(dataset_id)
            .execute(&mut *tx)
            .await?;

        for table_id in &lake_table_ids {
            sqlx::query("INSERT INTO dataset_tables (dataset_id, lake_table_id) VALUES ($1, $2)")
                .bind(dataset_id)
                .bind(table_id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "INSERT INTO lake_change_outbox (workspace_id,lake_table_id,change_type,producer_type,producer_id) VALUES ($1,NULL,'DATASET_MEMBERSHIP_CHANGED','DATASET',$2)",
        )
        .bind(workspace_id)
        .bind(dataset_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        Ok(Dataset {
            id: dataset_id,
            workspace_id,
            name: dataset.name,
            description: dataset.description,
            table_ids: lake_table_ids,
            created_at: dataset.created_at,
        })
    }

    async fn delete(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<(), sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM dataset_tables WHERE dataset_id = $1")
            .bind(dataset_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM datasets WHERE id = $1 AND workspace_id = $2")
            .bind(dataset_id)
            .bind(workspace_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO lake_change_outbox (workspace_id,lake_table_id,change_type,producer_type,producer_id) VALUES ($1,NULL,'DATASET_MEMBERSHIP_CHANGED','DATASET',$2)",
        )
        .bind(workspace_id)
        .bind(dataset_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
