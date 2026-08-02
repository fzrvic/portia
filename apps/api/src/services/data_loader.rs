use std::path::{Path, PathBuf};

fn validate_dataset_id(dataset_id: &str) -> Result<(), String> {
    if !dataset_id.is_empty()
        && dataset_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        Ok(())
    } else {
        Err("Invalid dataset identifier".to_string())
    }
}

pub fn template_path(dataset_id: &str) -> Option<PathBuf> {
    [
        PathBuf::from(format!("./data/templates/{dataset_id}.db")),
        PathBuf::from(format!("./apps/api/data/templates/{dataset_id}.db")),
    ]
    .into_iter()
    .find(|path| path.exists())
}

pub async fn read_template(dataset_id: String) -> Result<Vec<u8>, String> {
    validate_dataset_id(&dataset_id)?;
    let path = template_path(&dataset_id)
        .ok_or_else(|| format!("Dataset template '{dataset_id}' not found"))?;
    tokio::fs::read(path)
        .await
        .map_err(|error| error.to_string())
}

pub async fn provision(
    provider_type: String,
    env_uuid: String,
    dataset_id: String,
) -> Result<String, String> {
    validate_dataset_id(&dataset_id)?;
    tokio::task::spawn_blocking(move || {
        let extension = match provider_type.as_str() {
            "DUCKDB" => "duckdb",
            "SQLITE" => "db",
            _ => return Err(format!("Unsupported environment provider: {provider_type}")),
        };
        let target_file = format!("./data/env_storage/{env_uuid}/{dataset_id}.{extension}");
        let template = template_path(&dataset_id);
        crate::storage::provision_environment_database(
            &provider_type,
            template.as_deref(),
            Path::new(&target_file),
        )?;
        Ok(target_file)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub async fn provision_from_path(
    provider_type: String,
    env_uuid: String,
    dataset_id: String,
    source_path: PathBuf,
) -> Result<String, String> {
    validate_dataset_id(&dataset_id)?;
    tokio::task::spawn_blocking(move || {
        let extension = match provider_type.as_str() {
            "DUCKDB" => "duckdb",
            "SQLITE" => "db",
            _ => return Err(format!("Unsupported environment provider: {provider_type}")),
        };
        let target_file = format!("./data/env_storage/{env_uuid}/{dataset_id}.{extension}");
        crate::storage::provision_environment_database(
            &provider_type,
            Some(&source_path),
            Path::new(&target_file),
        )?;
        Ok(target_file)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::validate_dataset_id;

    #[test]
    fn rejects_dataset_path_traversal() {
        assert!(validate_dataset_id("chinook").is_ok());
        assert!(validate_dataset_id("../chinook").is_err());
    }
}
