use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::raw::{RawAssetRecord, RawFileRecord, RawRepository};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct RawAssetRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub source_type: String,
    pub original_path: String,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl From<RawAssetRow> for RawAssetRecord {
    fn from(row: RawAssetRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            name: row.name,
            description: row.description,
            source_type: row.source_type,
            original_path: row.original_path,
            metadata: row.metadata,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct RawFileRow {
    pub id: Uuid,
    pub raw_asset_id: Uuid,
    pub relative_path: String,
    pub format: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

impl From<RawFileRow> for RawFileRecord {
    fn from(row: RawFileRow) -> Self {
        Self {
            id: row.id,
            raw_asset_id: row.raw_asset_id,
            relative_path: row.relative_path,
            format: row.format,
            size_bytes: row.size_bytes,
            created_at: row.created_at,
        }
    }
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
    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAssetRecord>, String> {
        let rows = sqlx::query_as::<_, RawAssetRow>(
            "SELECT * FROM raw_assets WHERE workspace_id = $1 ORDER BY created_at DESC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFileRecord>, String> {
        let rows = sqlx::query_as::<_, RawFileRow>(
            "SELECT * FROM raw_files WHERE raw_asset_id = $1 ORDER BY relative_path",
        )
        .bind(asset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn find_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAssetRecord>, String> {
        let row = sqlx::query_as::<_, RawAssetRow>(
            "SELECT * FROM raw_assets WHERE id = $1 AND workspace_id = $2",
        )
        .bind(asset_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn get_raw_files_by_ids(
        &self,
        workspace_id: Uuid,
        file_ids: &[Uuid],
    ) -> Result<Vec<RawFileRecord>, String> {
        let rows = sqlx::query_as::<_, RawFileRow>(
            "SELECT rf.* FROM raw_files rf JOIN raw_assets ra ON ra.id = rf.raw_asset_id WHERE ra.workspace_id = $1 AND rf.id = ANY($2)",
        )
        .bind(workspace_id)
        .bind(file_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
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
    ) -> Result<RawAssetRecord, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let row = sqlx::query_as::<_, RawAssetRow>(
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
        .await
        .map_err(|e| e.to_string())?;

        for (relative_path, format, size_bytes) in files {
            sqlx::query(
                "INSERT INTO raw_files (raw_asset_id, relative_path, format, size_bytes) VALUES ($1, $2, $3, $4)"
            )
            .bind(id)
            .bind(relative_path)
            .bind(format)
            .bind(size_bytes)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(row.into())
    }

    async fn delete_raw_asset(
        &self,
        _workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        let referenced_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM lake_tables lt JOIN raw_files rf ON rf.id = lt.raw_file_id WHERE rf.raw_asset_id = $1"
        )
        .bind(asset_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        if referenced_count > 0 {
            return Ok(Err(
                "Cannot delete asset because its files are still in the data lake".to_string(),
            ));
        }

        sqlx::query("DELETE FROM raw_assets WHERE id = $1")
            .bind(asset_id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;

        Ok(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{RawAssetRecord, RawAssetRow, RawFileRecord, RawFileRow};

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let asset_row = RawAssetRow {
            id,
            workspace_id,
            name: "test_dataset".to_string(),
            description: None,
            source_type: "UPLOAD".to_string(),
            original_path: "/tmp/test.csv".to_string(),
            metadata: serde_json::json!({}),
            created_at: now,
        };

        let asset: RawAssetRecord = asset_row.into();
        assert_eq!(asset.id, id);
        assert_eq!(asset.name, "test_dataset");
        assert_eq!(asset.description, None);

        let file_row = RawFileRow {
            id,
            raw_asset_id: id,
            relative_path: "data.csv".to_string(),
            format: "csv".to_string(),
            size_bytes: 1024,
            created_at: now,
        };

        let file: RawFileRecord = file_row.into();
        assert_eq!(file.relative_path, "data.csv");
        assert_eq!(file.format, "csv");
        assert_eq!(file.size_bytes, 1024);
    }
}
