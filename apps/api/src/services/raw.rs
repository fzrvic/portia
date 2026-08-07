use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use super::object_storage;

pub const MAX_UPLOAD_BYTES: usize = 1024 * 1024 * 1024;
pub const ROOT: &str = "./data/env_storage/repository";

pub fn raw_dir(asset_id: Uuid) -> PathBuf {
    PathBuf::from(ROOT).join("raw").join(asset_id.to_string())
}

pub async fn upload_asset(asset_id: Uuid) -> Result<(), String> {
    object_storage::upload_directory(&format!("raw/{asset_id}"), &raw_dir(asset_id)).await
}

pub async fn hydrate_asset(asset_id: Uuid) -> Result<(), String> {
    let directory = raw_dir(asset_id);
    if directory.exists() {
        return Ok(());
    }
    object_storage::download_directory(&format!("raw/{asset_id}"), &directory).await
}

pub async fn delete_asset(asset_id: Uuid) -> Result<(), String> {
    object_storage::delete_prefix(&format!("raw/{asset_id}")).await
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
