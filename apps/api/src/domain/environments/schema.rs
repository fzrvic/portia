//! Environment table schema domain models.

use serde::{Deserialize, Serialize};

pub use crate::domain::data_schema::RelationColumn as ColumnSchema;

/// Environment table schema representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSchema {
    pub name: String,
    pub columns: Vec<ColumnSchema>,
}

impl TableSchema {
    pub fn new(name: &str, columns: Vec<ColumnSchema>) -> Result<Self, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Table name cannot be empty".to_string());
        }
        Ok(Self {
            name: trimmed.to_string(),
            columns,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_table_schema_creation() {
        let schema = TableSchema::new("users", vec![]).unwrap();
        assert_eq!(schema.name, "users");
        assert!(TableSchema::new("", vec![]).is_err());
    }
}
