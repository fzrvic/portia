//! RawAssetName value object and path safety validation.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Type-safe validated raw asset filename.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RawAssetName(String);

impl RawAssetName {
    pub fn new(raw: &str) -> Result<Self, String> {
        let name = raw.trim();
        if name.is_empty() {
            return Err("File name cannot be empty".to_string());
        }
        if name.contains(['/', '\\']) || name == "." || name == ".." {
            return Err("Invalid file name: directory traversal is forbidden".to_string());
        }
        if name.len() > 255 {
            return Err("File name must be 255 characters or shorter".to_string());
        }
        Ok(Self(name.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl AsRef<str> for RawAssetName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RawAssetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for RawAssetName {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl TryFrom<String> for RawAssetName {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl TryFrom<&str> for RawAssetName {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

/// Helper function to validate safe file name (backward compatibility).
pub fn safe_file_name(name: &str) -> Result<&str, String> {
    (!name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != "..")
        .then_some(name)
        .ok_or_else(|| "Invalid file name".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_and_empty_names() {
        assert!(RawAssetName::new("").is_err());
        assert!(RawAssetName::new("../secrets.csv").is_err());
        assert!(RawAssetName::new("nested/file.csv").is_err());
        assert!(RawAssetName::new(".").is_err());
        assert!(RawAssetName::new("..").is_err());

        let name = RawAssetName::new("  sales_2026.csv  ").unwrap();
        assert_eq!(name.as_str(), "sales_2026.csv");
        assert_eq!(name.to_string(), "sales_2026.csv");
    }
}
