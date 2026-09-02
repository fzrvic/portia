//! DatasetName value object representing a validated, normalized dataset name.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DatasetName(String);

impl DatasetName {
    pub fn new(raw: &str) -> Result<Self, String> {
        let name = raw.trim().to_string();
        if name.is_empty() {
            Err("Dataset name is required".to_string())
        } else if name.len() > 255 {
            Err("Dataset name must be 255 characters or shorter".to_string())
        } else {
            Ok(Self(name))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl AsRef<str> for DatasetName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DatasetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for DatasetName {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl TryFrom<String> for DatasetName {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl TryFrom<&str> for DatasetName {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_normalizes_dataset_name() {
        assert!(DatasetName::new("").is_err());
        assert!(DatasetName::new("   ").is_err());
        assert!(DatasetName::new(&"a".repeat(256)).is_err());

        let name = DatasetName::new(" marketing_campaign ").unwrap();
        assert_eq!(name.as_str(), "marketing_campaign");
        assert_eq!(name.to_string(), "marketing_campaign");
        assert_eq!(name.into_inner(), "marketing_campaign");
    }

    #[test]
    fn parses_from_str_and_try_from() {
        let parsed: DatasetName = "finance_2026".parse().unwrap();
        assert_eq!(parsed.as_str(), "finance_2026");

        let converted: Result<DatasetName, _> = "sales".try_into();
        assert!(converted.is_ok());
    }
}
