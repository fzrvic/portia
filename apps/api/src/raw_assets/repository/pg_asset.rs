use super::super::model::ImportProvider;

use super::super::model::RawAsset;

use super::super::model::RawAssetFormat;

use super::super::model::RawAssetName;

use super::super::model::RawFile;

use super::*;

use chrono::DateTime;

use chrono::Utc;

use sqlx::FromRow;

use sqlx::PgPool;

use std::path::Path;

use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub(crate) struct RawAssetRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    #[allow(dead_code)]
    pub description: Option<String>,
    pub source_type: String,
    pub original_path: String,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl RawAssetRow {
    pub fn to_domain(self, files: Vec<RawFile>) -> Result<RawAsset, String> {
        let name = RawAssetName::new(&self.name)?;
        let format = RawAssetFormat::from_path(Path::new(&self.original_path))
            .unwrap_or(RawAssetFormat::Csv);
        let provider = match self.source_type.to_ascii_uppercase().as_str() {
            "KAGGLE" => ImportProvider::Kaggle {
                dataset_ref: self
                    .metadata
                    .get("dataset_ref")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                file_name: Some(self.name.clone()),
                source_metadata: self.metadata.clone(),
            },
            "GOOGLE_DRIVE" => ImportProvider::GoogleDrive {
                file_id: self
                    .metadata
                    .get("file_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                file_name: Some(self.name.clone()),
                source_metadata: self.metadata.clone(),
            },
            "URL" => ImportProvider::Url {
                source_host: self.metadata.get("source_host").and_then(|value| value.as_str())
                    .unwrap_or_default().to_string(),
                file_name: self.metadata.get("file_name").and_then(|value| value.as_str())
                    .unwrap_or(&self.name).to_string(),
                imported_at: self.created_at,
            },
            _ => ImportProvider::DirectUpload {
                file_name: self.name.clone(),
            },
        };
        let total_size: i64 = files.iter().map(|f| f.file_size_bytes).sum();

        RawAsset::new(
            self.id,
            self.workspace_id,
            name,
            &self.original_path,
            total_size,
            format,
            provider,
            files,
            self.created_at,
        )
    }
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct RawFileRow {
    pub id: Uuid,
    pub raw_asset_id: Uuid,
    pub relative_path: String,
    #[allow(dead_code)]
    pub format: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

impl RawFileRow {
    pub fn to_domain(self) -> Result<RawFile, String> {
        RawFile::new(
            self.id,
            self.raw_asset_id,
            &self.relative_path,
            &self.relative_path,
            self.size_bytes,
            None,
            self.created_at,
        )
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

impl PostgresRawRepository {
    pub(crate) async fn insert_raw_asset(
        conn: &mut sqlx::PgConnection,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        source_type: &str,
        original_path: String,
        metadata: serde_json::Value,
        files: Vec<(String, String, i64)>,
    ) -> Result<RawAsset, String> {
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
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| e.to_string())?;

        let mut domain_files = Vec::new();
        for (relative_path, format, size_bytes) in files {
            let file_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO raw_files (id, raw_asset_id, relative_path, format, size_bytes) VALUES ($1, $2, $3, $4, $5)"
            )
            .bind(file_id)
            .bind(id)
            .bind(&relative_path)
            .bind(&format)
            .bind(size_bytes)
            .execute(&mut *conn)
            .await
            .map_err(|e| e.to_string())?;

            domain_files.push(RawFile::new(
                file_id,
                id,
                &relative_path,
                &relative_path,
                size_bytes,
                None,
                Utc::now(),
            )?);
        }
        row.to_domain(domain_files)
    }
}

#[async_trait::async_trait]
impl RawRepository for PostgresRawRepository {
    async fn has_source_key(&self, workspace_id: Uuid, source_key: &str) -> Result<bool, String> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM raw_assets WHERE workspace_id = $1 AND metadata->>'source_key' = $2)",
        )
        .bind(workspace_id)
        .bind(source_key)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, String> {
        let rows = sqlx::query_as::<_, RawAssetRow>(
            "SELECT * FROM raw_assets WHERE workspace_id = $1 ORDER BY created_at DESC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        rows.into_iter().map(|r| r.to_domain(vec![])).collect()
    }

    async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFile>, String> {
        let rows = sqlx::query_as::<_, RawFileRow>(
            "SELECT * FROM raw_files WHERE raw_asset_id = $1 ORDER BY relative_path",
        )
        .bind(asset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        rows.into_iter().map(RawFileRow::to_domain).collect()
    }

    async fn find_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<RawAsset>, String> {
        let row = sqlx::query_as::<_, RawAssetRow>(
            "SELECT * FROM raw_assets WHERE id = $1 AND workspace_id = $2",
        )
        .bind(asset_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        match row {
            Some(r) => {
                let files = self.list_files(asset_id).await?;
                r.to_domain(files).map(Some)
            }
            None => Ok(None),
        }
    }

    async fn get_raw_files_by_ids(
        &self,
        workspace_id: Uuid,
        file_ids: &[Uuid],
    ) -> Result<Vec<RawFile>, String> {
        let rows = sqlx::query_as::<_, RawFileRow>(
            "SELECT rf.* FROM raw_files rf JOIN raw_assets ra ON ra.id = rf.raw_asset_id WHERE ra.workspace_id = $1 AND rf.id = ANY($2)",
        )
        .bind(workspace_id)
        .bind(file_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        rows.into_iter().map(RawFileRow::to_domain).collect()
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
    ) -> Result<RawAsset, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let asset = Self::insert_raw_asset(
            &mut tx, id, workspace_id, name, description, source_type, original_path, metadata, files,
        ).await?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(asset)
    }

    async fn delete_raw_asset(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;

        sqlx::query(
            "DELETE FROM raw_files WHERE raw_asset_id = $1 AND EXISTS(SELECT 1 FROM raw_assets WHERE id = $1 AND workspace_id = $2)",
        )
        .bind(asset_id)
        .bind(workspace_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        sqlx::query("DELETE FROM raw_assets WHERE id = $1 AND workspace_id = $2")
            .bind(asset_id)
            .bind(workspace_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        tx.commit().await.map_err(|e| e.to_string())?;

        Ok(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use uuid::Uuid;

    use super::{
        GoogleDriveJobRepository, RawAssetRow, RawFileRow, RawJobRepository, RawRepository,
    };
    use crate::raw_assets::importer::GoogleDriveImporter;
    use crate::raw_assets::importer::KaggleImporter;
    use crate::raw_assets::storage::RawStorageManager;

    #[test]
    fn repository_contracts_support_trait_object_injection() {
        fn accepts_repo(_: Option<&dyn RawRepository>) {}
        fn accepts_storage(_: Option<&dyn RawStorageManager>) {}
        fn accepts_kaggle_repo(_: Option<&dyn RawJobRepository>) {}
        fn accepts_kaggle_importer(_: Option<&dyn KaggleImporter>) {}
        fn accepts_drive_repo(_: Option<&dyn GoogleDriveJobRepository>) {}
        fn accepts_drive_importer(_: Option<&dyn GoogleDriveImporter>) {}
        accepts_repo(None);
        accepts_storage(None);
        accepts_kaggle_repo(None);
        accepts_kaggle_importer(None);
        accepts_drive_repo(None);
        accepts_drive_importer(None);
    }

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

        let mut invalid = asset_row.clone();
        invalid.name = String::new();
        assert!(invalid.to_domain(vec![]).is_err());

        let asset = asset_row.to_domain(vec![]).unwrap();
        assert_eq!(asset.id, id);
        assert_eq!(asset.original_file_name.as_str(), "test_dataset");

        let file_row = RawFileRow {
            id,
            raw_asset_id: id,
            relative_path: "data.csv".to_string(),
            format: "csv".to_string(),
            size_bytes: 1024,
            created_at: now,
        };

        let file = file_row.to_domain().unwrap();
        assert_eq!(file.original_file_name, "data.csv");
        assert_eq!(file.file_size_bytes, 1024);
    }
}
