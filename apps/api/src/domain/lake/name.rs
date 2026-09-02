//! Lake table naming, normalization, and validation rules.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Type-safe, validated Lake table identifier.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LakeTableName(String);

impl LakeTableName {
    pub fn new(raw: &str) -> Result<Self, String> {
        let name = normalized_table_name(raw)?;
        Ok(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl AsRef<str> for LakeTableName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LakeTableName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for LakeTableName {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl TryFrom<String> for LakeTableName {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl TryFrom<&str> for LakeTableName {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DatasetTableMembership {
    pub dataset_name: String,
    pub table_name: LakeTableName,
}

impl DatasetTableMembership {
    pub fn new(dataset_name: impl Into<String>, table_name: LakeTableName) -> Result<Self, String> {
        let dataset_name = crate::domain::datasets::validate_name(&dataset_name.into())?;
        Ok(Self {
            dataset_name,
            table_name,
        })
    }
}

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
    use super::*;

    #[test]
    fn normalizes_lake_table_names() {
        assert_eq!(
            normalized_table_name(" Orders-2026 ").unwrap(),
            "Orders_2026"
        );
        assert!(normalized_table_name(" ").is_err());

        let table_name = LakeTableName::new(" user-events ").unwrap();
        assert_eq!(table_name.as_str(), "user_events");
        assert_eq!(table_name.to_string(), "user_events");
    }

    #[test]
    fn constructs_membership() {
        let name = LakeTableName::new("orders").unwrap();
        let membership = DatasetTableMembership::new("sales", name).unwrap();
        assert_eq!(membership.dataset_name, "sales");
        assert!(DatasetTableMembership::new(" ", LakeTableName::new("orders").unwrap()).is_err());
    }
}
