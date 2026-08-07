use sqlx::PgPool;
use uuid::Uuid;
use crate::models::{CreateDatasetReq, Dataset};

#[async_trait::async_trait]
pub trait DatasetRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Dataset>, sqlx::Error>;
    async fn create(&self, workspace_id: Uuid, payload: CreateDatasetReq) -> Result<Dataset, sqlx::Error>;
    async fn find(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<Option<Dataset>, sqlx::Error>;
    async fn exists_by_uri(&self, workspace_id: Uuid, uri: &str) -> Result<bool, sqlx::Error>;
    async fn insert(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        name: String,
        description: Option<String>,
        uri_or_path: String,
        table_count: i32,
    ) -> Result<Option<Dataset>, sqlx::Error>;
    async fn update(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        name: String,
        description: Option<String>,
    ) -> Result<Option<Dataset>, sqlx::Error>;
    async fn delete(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<Option<Dataset>, sqlx::Error>;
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
        sqlx::query_as::<_, Dataset>(
            "SELECT * FROM datasets WHERE workspace_id = $1 ORDER BY created_at DESC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
    }

    async fn create(
        &self,
        workspace_id: Uuid,
        payload: CreateDatasetReq,
    ) -> Result<Dataset, sqlx::Error> {
        sqlx::query_as::<_, Dataset>(
            "INSERT INTO datasets (workspace_id, storage_id, name, description, source_type, uri_or_path, table_count) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING *",
        )
        .bind(workspace_id)
        .bind(payload.storage_id)
        .bind(payload.name)
        .bind(payload.description)
        .bind(payload.source_type)
        .bind(payload.uri_or_path)
        .bind(payload.table_count.unwrap_or(0))
        .fetch_one(&self.pool)
        .await
    }

    async fn find(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<Option<Dataset>, sqlx::Error> {
        sqlx::query_as::<_, Dataset>("SELECT * FROM datasets WHERE id = $1 AND workspace_id = $2")
            .bind(dataset_id)
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await
    }

    async fn exists_by_uri(
        &self,
        workspace_id: Uuid,
        uri: &str,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM datasets WHERE workspace_id = $1 AND uri_or_path = $2)")
            .bind(workspace_id)
            .bind(uri)
            .fetch_one(&self.pool)
            .await
    }

    async fn insert(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        name: String,
        description: Option<String>,
        uri_or_path: String,
        table_count: i32,
    ) -> Result<Option<Dataset>, sqlx::Error> {
        let storage_id = sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM storages WHERE workspace_id = $1 AND storage_type = 'BACKEND_FILE' ORDER BY created_at LIMIT 1",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(storage_id) = storage_id else {
            return Ok(None);
        };

        let dataset = sqlx::query_as::<_, Dataset>(
            "INSERT INTO datasets (id, workspace_id, storage_id, name, description, source_type, uri_or_path, table_count) VALUES ($1, $2, $3, $4, $5, 'SQLITE', $6, $7) RETURNING *",
        )
        .bind(dataset_id)
        .bind(workspace_id)
        .bind(storage_id)
        .bind(name)
        .bind(description)
        .bind(uri_or_path)
        .bind(table_count)
        .fetch_one(&self.pool)
        .await?;

        Ok(Some(dataset))
    }

    async fn update(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        name: String,
        description: Option<String>,
    ) -> Result<Option<Dataset>, sqlx::Error> {
        sqlx::query_as::<_, Dataset>(
            "UPDATE datasets SET name = $3, description = $4 WHERE id = $1 AND workspace_id = $2 RETURNING *",
        )
        .bind(dataset_id)
        .bind(workspace_id)
        .bind(name)
        .bind(description)
        .fetch_optional(&self.pool)
        .await
    }

    async fn delete(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<Option<Dataset>, sqlx::Error> {
        let dataset = self.find(workspace_id, dataset_id).await?;
        if dataset.is_some() {
            sqlx::query("DELETE FROM datasets WHERE id = $1 AND workspace_id = $2")
                .bind(dataset_id)
                .bind(workspace_id)
                .execute(&self.pool)
                .await?;
        }
        Ok(dataset)
    }
}

pub fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        Err("Dataset name is required".to_string())
    } else if name.len() > 255 {
        Err("Dataset name must be 255 characters or shorter".to_string())
    } else {
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::validate_name;

    #[test]
    fn validates_dataset_name_inputs() {
        assert!(validate_name("").is_err());
        assert!(validate_name("   ").is_err());
        assert!(validate_name(&"a".repeat(256)).is_err());
        assert_eq!(validate_name("  sales_data  ").unwrap(), "sales_data");
    }
}
