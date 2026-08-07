use std::fs;
use std::path::{Path, PathBuf};
use sqlx::PgPool;
use uuid::Uuid;
use crate::models::{RawAsset, RawFile};

pub const MAX_UPLOAD_BYTES: usize = 1024 * 1024 * 1024;
pub const ROOT: &str = "./data/env_storage/repository";

pub fn raw_dir(asset_id: Uuid) -> PathBuf {
    PathBuf::from(ROOT).join("raw").join(asset_id.to_string())
}

pub fn original_path(asset_id: Uuid, name: &str) -> Result<PathBuf, String> {
    Ok(raw_dir(asset_id).join("original").join(safe_name(name)?))
}

pub fn safe_name(name: &str) -> Result<&str, String> {
    (!name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != "..")
        .then_some(name)
        .ok_or_else(|| "Invalid file name".to_string())
}

pub fn format_for(path: &Path) -> Option<&'static str> {
    match path
        .extension()?
        .to_string_lossy()
        .to_ascii_lowercase()
        .as_str()
    {
        "csv" => Some("CSV"),
        "jsonl" | "ndjson" => Some("JSONL"),
        "parquet" => Some("PARQUET"),
        "sqlite" | "sqlite3" | "db" => Some("SQLITE"),
        _ => None,
    }
}

// Queries (Read Side)
#[async_trait::async_trait]
pub trait RawRepository: Send + Sync {
    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, sqlx::Error>;
    async fn list_files(&self, asset_id: Uuid) -> Result<Vec<RawFile>, sqlx::Error>;
    async fn find_raw_asset(&self, workspace_id: Uuid, asset_id: Uuid) -> Result<Option<RawAsset>, sqlx::Error>;
    async fn get_raw_files_by_ids(&self, workspace_id: Uuid, file_ids: &[Uuid]) -> Result<Vec<RawFile>, sqlx::Error>;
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
            "SELECT * FROM raw_assets WHERE id = $1 AND workspace_id = $2"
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
            return Ok(Err("Cannot delete asset because its files are still in the data lake".to_string()));
        }

        sqlx::query("DELETE FROM raw_assets WHERE id = $1")
            .bind(asset_id)
            .execute(&self.pool)
            .await?;

        Ok(Ok(()))
    }
}

pub fn discover_raw_files(asset_id: Uuid) -> Result<Vec<(String, String, i64)>, String> {
    let root = raw_dir(asset_id).join("files");
    let mut found = Vec::new();
    walk_files(&root, &root, &mut found)?;
    Ok(found)
}

fn walk_files(
    root: &Path,
    dir: &Path,
    found: &mut Vec<(String, String, i64)>,
) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            walk_files(root, &path, found)?;
            continue;
        }
        if let Some(format) = format_for(&path) {
            let relative = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .to_string();
            found.push((
                relative,
                format.to_string(),
                entry.metadata().map_err(|e| e.to_string())?.len() as i64,
            ));
        }
    }
    Ok(())
}

// Commands (Write Side)
pub fn unpack_or_copy(asset_id: Uuid, original: &Path) -> Result<(), String> {
    let files = raw_dir(asset_id).join("files");
    fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    if original
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        let archive = fs::File::open(original).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(archive).map_err(|e| format!("Invalid ZIP: {e}"))?;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            let enclosed = entry
                .enclosed_name()
                .ok_or_else(|| "ZIP contains an unsafe path".to_string())?
                .to_owned();
            if entry.is_dir() {
                continue;
            }
            let destination = files.join(enclosed);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut output = fs::File::create(destination).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
        }
    } else {
        let destination = files.join(safe_name(
            original
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| "Invalid file name".to_string())?,
        )?);
        fs::copy(original, destination).map_err(|e| e.to_string())?;
    }
    Ok(())
}



#[cfg(test)]
mod tests {
    use super::{format_for, safe_name};
    use std::path::Path;
    #[test]
    fn scopes_names_and_formats() {
        assert!(safe_name("../bad").is_err());
        assert_eq!(format_for(Path::new("rows.JSONL")), Some("JSONL"));
        assert_eq!(format_for(Path::new("rows.txt")), None);
    }
}
