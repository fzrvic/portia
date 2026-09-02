//! Lake table lifecycle status models.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Lifecycle status of a governed Lake table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LakeTableStatus {
    Active,
    Archived,
    Deleted,
}

impl LakeTableStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "ACTIVE",
            Self::Archived => "ARCHIVED",
            Self::Deleted => "DELETED",
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Active)
    }

    pub fn is_deleted(&self) -> bool {
        matches!(self, Self::Deleted)
    }
}

impl fmt::Display for LakeTableStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for LakeTableStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "ACTIVE" | "READY" => Ok(Self::Active),
            "ARCHIVED" => Ok(Self::Archived),
            "DELETED" => Ok(Self::Deleted),
            other => Err(format!("Unknown lake table status: '{other}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_status_parsing_and_predicates() {
        assert_eq!(
            "ACTIVE".parse::<LakeTableStatus>().unwrap(),
            LakeTableStatus::Active
        );
        assert_eq!(
            "active".parse::<LakeTableStatus>().unwrap(),
            LakeTableStatus::Active
        );
        assert_eq!(
            "DELETED".parse::<LakeTableStatus>().unwrap(),
            LakeTableStatus::Deleted
        );
        assert!("unknown".parse::<LakeTableStatus>().is_err());

        assert!(LakeTableStatus::Active.is_active());
        assert!(!LakeTableStatus::Active.is_deleted());
        assert!(LakeTableStatus::Deleted.is_deleted());
    }
}
