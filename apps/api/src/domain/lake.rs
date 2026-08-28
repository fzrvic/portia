pub fn normalized_table_name(value: &str) -> Result<String, String> {
    quoted_table_name(value).map(|name| name.trim_matches('"').to_string())
}

pub fn quoted_table_name(value: &str) -> Result<String, String> {
    let cleaned = value.trim().replace(
        |character: char| !character.is_ascii_alphanumeric() && character != '_',
        "_",
    );
    (!cleaned.is_empty() && cleaned.len() <= 255)
        .then_some(format!("\"{}\"", cleaned.replace('"', "\"\"")))
        .ok_or_else(|| "Invalid lake table name".to_string())
}

#[cfg(test)]
mod tests {
    use super::normalized_table_name;

    #[test]
    fn normalizes_lake_table_names() {
        assert_eq!(
            normalized_table_name(" Orders-2026 ").unwrap(),
            "Orders_2026"
        );
        assert!(normalized_table_name(" ").is_err());
    }
}
