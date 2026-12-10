//! Offline extension loading. Build-time downloads are pinned; runtime never INSTALLs.
use duckdb::Connection;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
};
#[derive(Deserialize)]
struct Lock {
    duckdb_version: String,
    platforms: HashMap<String, Entry>,
}
#[derive(Deserialize)]
struct Entry {
    sha256: String,
}
#[derive(Clone)]
pub struct BundledExtensions {
    directory: PathBuf,
}
impl BundledExtensions {
    pub fn new(directory: &Path) -> Result<Self, String> {
        if !directory.is_absolute() {
            return Err("Extension bundle path must be absolute".into());
        }
        let directory = directory.canonicalize().map_err(|e| e.to_string())?;
        if !directory.is_dir() {
            return Err("Extension bundle must be a directory".into());
        }
        Ok(Self { directory })
    }
    pub fn load_ducklake(&self, c: &Connection) -> Result<(), String> {
        let lock: Lock =
            serde_json::from_str(include_str!("../../resources/duckdb-extensions.lock.json"))
                .map_err(|e| e.to_string())?;
        let version: String = c
            .query_row("SELECT version()", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let platform: String = c
            .query_row("PRAGMA platform", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if version != lock.duckdb_version {
            return Err("DuckDB version does not match the bundled extension lock".into());
        }
        let entry = lock
            .platforms
            .get(&platform)
            .ok_or_else(|| format!("Unsupported extension platform: {platform}"))?;
        let path = self.directory.join("ducklake.duckdb_extension");
        if path.canonicalize().map_err(|e| e.to_string())? != path {
            return Err("Bundled extension must not be a symbolic link".into());
        }
        let mut file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let mut block = [0u8; 65536];
        loop {
            let n = file.read(&mut block).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hash.update(&block[..n]);
        }
        if format!("{:x}", hash.finalize()) != entry.sha256 {
            return Err("Bundled DuckLake extension checksum mismatch".into());
        }
        c.execute_batch(
            "SET autoinstall_known_extensions=false; SET autoload_known_extensions=false;",
        )
        .map_err(|e| e.to_string())?;
        // Signature validation remains enabled in DuckDB. Parquet is statically bundled.
        c.execute_batch(&format!(
            "LOAD '{}'; LOAD parquet;",
            path.to_string_lossy().replace('\'', "''")
        ))
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absent_or_tampered_extensions_are_rejected_without_downloads() {
        assert!(BundledExtensions::new(Path::new("relative")).is_err());
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&root).unwrap();
        let bundle = BundledExtensions::new(&root).unwrap();
        let c = Connection::open_in_memory().unwrap();
        assert!(bundle.load_ducklake(&c).is_err());
        std::fs::write(root.join("ducklake.duckdb_extension"), b"tampered").unwrap();
        assert!(bundle.load_ducklake(&c).unwrap_err().contains("checksum"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
