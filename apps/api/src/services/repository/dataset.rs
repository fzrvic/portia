use sqlx::PgPool;
use uuid::Uuid;
use crate::repositories::RepositoryDataset;

pub fn validate_repository_dataset_name(name: &str) -> Result<String, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        Err("Repository dataset name is required".to_string())
    } else if name.len() > 255 {
        Err("Repository dataset name must be 255 characters or shorter".to_string())
    } else {
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::validate_repository_dataset_name;
    #[test]
    fn validates_repository_dataset_name_inputs() {
        assert!(validate_repository_dataset_name("").is_err());
        assert!(validate_repository_dataset_name(&"a".repeat(256)).is_err());
        assert_eq!(
            validate_repository_dataset_name(" marketing_campaign ").unwrap(),
            "marketing_campaign"
        );
    }
}
