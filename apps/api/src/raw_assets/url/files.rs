use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::Path,
};
use uuid::Uuid;

use crate::{raw_assets::RawAssetFormat, storage::local_raw};

const MAX_ARCHIVE_ENTRIES: usize = 1000;
const MAX_ARCHIVE_PATH_DEPTH: usize = 16;

pub(super) fn prepare(
    candidate_id: Uuid,
    original: &Path,
    max_expanded_bytes: u64,
) -> Result<(), String> {
    validate_content(original)?;
    if RawAssetFormat::from_path(original) != Some(RawAssetFormat::Zip) {
        return local_raw::unpack_or_copy(candidate_id, original);
    }

    let mut archive = zip::ZipArchive::new(File::open(original).map_err(|e| e.to_string())?)
        .map_err(|_| "Invalid ZIP archive")?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err("ZIP archive contains too many entries".into());
    }
    let files = local_raw::raw_dir(candidate_id).join("files");
    fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    let mut remaining = max_expanded_bytes;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|_| "Invalid ZIP entry")?;
        let path = entry.enclosed_name().ok_or("Unsafe ZIP entry path")?;
        if path.components().count() > MAX_ARCHIVE_PATH_DEPTH || entry.is_symlink() {
            return Err("Unsafe ZIP entry path".into());
        }
        if entry.is_dir() || !RawAssetFormat::from_path(&path).is_some_and(|kind| kind.is_tabular())
        {
            continue;
        }
        if entry.size() > remaining {
            return Err("Expanded ZIP exceeds the byte limit".into());
        }
        let destination = files.join(path);
        let parent = destination.parent().ok_or("Invalid ZIP destination")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
            .map_err(|e| e.to_string())?;
        let bytes = io::copy(
            &mut entry.by_ref().take(remaining.saturating_add(1)),
            &mut output,
        )
        .map_err(|e| e.to_string())?;
        remaining = remaining
            .checked_sub(bytes)
            .ok_or("Expanded ZIP exceeds the byte limit")?;
        validate_content(&destination)?;
    }
    Ok(())
}

fn validate_content(path: &Path) -> Result<(), String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut prefix = [0_u8; 512];
    let bytes = file.read(&mut prefix).map_err(|e| e.to_string())?;
    let content = &prefix[..bytes];
    let valid = match RawAssetFormat::from_path(path) {
        Some(RawAssetFormat::Sqlite) => content.starts_with(b"SQLite format 3\0"),
        Some(RawAssetFormat::Parquet) => content.starts_with(b"PAR1"),
        Some(RawAssetFormat::Zip) => {
            content.starts_with(b"PK\x03\x04") || content.starts_with(b"PK\x05\x06")
        }
        Some(RawAssetFormat::Csv | RawAssetFormat::Jsonl) => {
            let text = String::from_utf8_lossy(content);
            let start = text
                .trim_start_matches('\u{feff}')
                .trim_start()
                .to_ascii_lowercase();
            bytes > 0
                && !content.contains(&0)
                && !start.starts_with("<!doctype html")
                && !start.starts_with("<html")
        }
        None => false,
    };
    valid
        .then_some(())
        .ok_or("File content does not match a supported format".into())
}
