/// Validates that a dbt project name complies with domain invariants:
/// - Must not be empty or solely whitespace
/// - Must not exceed 255 characters
pub fn validate_project_name(value: impl Into<String>) -> Result<String, String> {
    let value = value.into().trim().to_string();
    if value.is_empty() {
        Err("dbt project name cannot be empty".to_string())
    } else if value.len() > 255 {
        Err("dbt project name must be between 1 and 255 characters".to_string())
    } else {
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::validate_project_name;

    #[test]
    fn validates_project_names_correctly() {
        assert!(validate_project_name("").is_err());
        assert!(validate_project_name("   ").is_err());
        assert!(validate_project_name("a".repeat(256)).is_err());

        assert_eq!(validate_project_name("analytics").unwrap(), "analytics");
        assert_eq!(
            validate_project_name("  core_models  ").unwrap(),
            "core_models"
        );
    }
}
