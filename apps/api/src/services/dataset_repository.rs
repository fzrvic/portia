use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::repositories::Dataset;

pub const MAX_UPLOAD_BYTES: usize = 50 * 1024 * 1024;

pub fn upload_path(dataset_id: Uuid) -> PathBuf {
    PathBuf::from(format!("./data/env_storage/repository/{dataset_id}.sqlite"))
}

pub fn upload_reference(dataset_id: Uuid) -> String {
    format!("repository/{dataset_id}.sqlite")
}

pub fn source_path(dataset: &Dataset) -> Result<PathBuf, String> {
    if let Some(template_id) = dataset.uri_or_path.strip_prefix("builtin:") {
        return crate::services::data_loader::template_path(template_id)
            .ok_or_else(|| format!("Dataset template '{template_id}' not found"));
    }
    if dataset.uri_or_path == upload_reference(dataset.id) {
        let path = upload_path(dataset.id);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err("Dataset source file not found".to_string())
}

pub fn inspect_sqlite(path: &Path) -> Result<i32, String> {
    let connection = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| "Upload must be a valid SQLite database".to_string())?;
    let integrity: String = connection
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|_| "Upload must be a valid SQLite database".to_string())?;
    if integrity != "ok" {
        return Err("Upload failed SQLite integrity check".to_string());
    }
    connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())
}

pub async fn inspect_sqlite_async(path: PathBuf) -> Result<i32, String> {
    tokio::task::spawn_blocking(move || inspect_sqlite(&path))
        .await
        .map_err(|error| error.to_string())?
}

pub async fn remove_upload(dataset: &Dataset) -> Result<(), String> {
    if dataset.uri_or_path == upload_reference(dataset.id) {
        match tokio::fs::remove_file(upload_path(dataset.id)).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{inspect_sqlite, upload_path, upload_reference};

    #[test]
    fn inspects_sqlite_and_keeps_upload_paths_scoped() {
        let directory =
            std::env::temp_dir().join(format!("learnsql-repository-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let database = directory.join("source.sqlite");
        let connection = rusqlite::Connection::open(&database).unwrap();
        connection
            .execute_batch("CREATE TABLE items (id INTEGER);")
            .unwrap();
        drop(connection);
        assert_eq!(inspect_sqlite(&database).unwrap(), 1);
        let id = uuid::Uuid::new_v4();
        assert_eq!(upload_reference(id), format!("repository/{id}.sqlite"));
        assert!(upload_path(id).ends_with(format!("{id}.sqlite")));
        std::fs::remove_dir_all(directory).unwrap();
    }
}
