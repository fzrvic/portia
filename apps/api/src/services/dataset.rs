pub fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        Err("Dataset name is required".to_string())
    } else if name.len() > 255 {
        Err("Dataset name must be 255 characters or shorter".to_string())
    } else {
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::validate_name;

    #[test]
    fn validates_dataset_name_inputs() {
        assert!(validate_name("").is_err());
        assert!(validate_name("   ").is_err());
        assert!(validate_name(&"a".repeat(256)).is_err());
        assert_eq!(validate_name("  sales_data  ").unwrap(), "sales_data");
    }
}

