use sqlx::PgPool;
use uuid::Uuid;

use crate::repositories::{RawAsset, RawFile};

#[async_trait::async_trait]
pub trait RawRepository: Send + Sync {
    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, sqlx::Error>;
    async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFile>, sqlx::Error>;
    async fn find_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAsset>, sqlx::Error>;
    async fn get_raw_files_by_ids(
        &self,
        workspace_id: Uuid,
        file_ids: &[Uuid],
    ) -> Result<Vec<RawFile>, sqlx::Error>;
    async fn create_raw_asset(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        source_type: &str,
        original_path: String,
        metadata: serde_json::Value,
        files: Vec<(String, String, i64)>,
    ) -> Result<RawAsset, sqlx::Error>;
    async fn delete_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, sqlx::Error>;
}

#[derive(Clone)]
pub struct PostgresRawRepository {
    pool: PgPool,
}

impl PostgresRawRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl RawRepository for PostgresRawRepository {
    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM raw_assets WHERE workspace_id = $1 ORDER BY created_at DESC")
            .bind(workspace_id)
            .fetch_all(&self.pool)
            .await
    }

    async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFile>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM raw_files WHERE raw_asset_id = $1 ORDER BY relative_path")
            .bind(asset_id)
            .fetch_all(&self.pool)
            .await
    }

    async fn find_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAsset>, sqlx::Error> {
        sqlx::query_as::<_, RawAsset>(
            "SELECT * FROM raw_assets WHERE id = $1 AND workspace_id = $2",
        )
        .bind(asset_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
    }

    async fn get_raw_files_by_ids(
        &self,
        workspace_id: Uuid,
        file_ids: &[Uuid],
    ) -> Result<Vec<RawFile>, sqlx::Error> {
        sqlx::query_as::<_, RawFile>(
            "SELECT rf.* FROM raw_files rf JOIN raw_assets ra ON ra.id = rf.raw_asset_id WHERE ra.workspace_id = $1 AND rf.id = ANY($2)"
        )
        .bind(workspace_id)
        .bind(file_ids)
        .fetch_all(&self.pool)
        .await
    }

    async fn create_raw_asset(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        source_type: &str,
        original_path: String,
        metadata: serde_json::Value,
        files: Vec<(String, String, i64)>,
    ) -> Result<RawAsset, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let asset = sqlx::query_as::<_, RawAsset>(
            "INSERT INTO raw_assets (id, workspace_id, name, description, source_type, original_path, metadata) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(name)
        .bind(description)
        .bind(source_type)
        .bind(original_path)
        .bind(metadata)
        .fetch_one(&mut *tx)
        .await?;

        for (relative_path, format, size_bytes) in files {
            sqlx::query(
                "INSERT INTO raw_files (raw_asset_id, relative_path, format, size_bytes) VALUES ($1, $2, $3, $4)"
            )
            .bind(id)
            .bind(relative_path)
            .bind(format)
            .bind(size_bytes)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(asset)
    }

    async fn delete_raw_asset(
        &self,
        _workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, sqlx::Error> {
        let referenced_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM lake_tables lt JOIN raw_files rf ON rf.id = lt.raw_file_id WHERE rf.raw_asset_id = $1"
        )
        .bind(asset_id)
        .fetch_one(&self.pool)
        .await?;

        if referenced_count > 0 {
            return Ok(Err(
                "Cannot delete asset because its files are still in the data lake".to_string(),
            ));
        }

        sqlx::query("DELETE FROM raw_assets WHERE id = $1")
            .bind(asset_id)
            .execute(&self.pool)
            .await?;

        Ok(Ok(()))
    }
}
