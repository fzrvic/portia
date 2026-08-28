use std::path::Path;

pub fn safe_file_name(name: &str) -> Result<&str, String> {
    (!name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != "..")
        .then_some(name)
        .ok_or_else(|| "Invalid file name".to_string())
}

pub fn supported_format(path: &Path) -> Option<&'static str> {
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

#[cfg(test)]
mod tests {
    use super::{safe_file_name, supported_format};
    use std::path::Path;

    #[test]
    fn rejects_unsafe_file_names() {
        assert!(safe_file_name("../secrets.csv").is_err());
        assert!(safe_file_name("nested/file.csv").is_err());
        assert_eq!(safe_file_name("source.csv").unwrap(), "source.csv");
    }

    #[test]
    fn recognizes_supported_raw_asset_formats() {
        assert_eq!(supported_format(Path::new("data.CSV")), Some("CSV"));
        assert_eq!(supported_format(Path::new("data.ndjson")), Some("JSONL"));
        assert_eq!(supported_format(Path::new("data.txt")), None);
    }
}
