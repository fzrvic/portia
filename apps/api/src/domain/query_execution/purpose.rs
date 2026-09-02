//! Query purpose enum and limit policies.

use std::{fmt, str::FromStr};
use serde::{Deserialize, Serialize};

/// Purpose of query execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum QueryPurpose {
    Editor,
    Preview,
}

impl QueryPurpose {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Editor => "EDITOR",
            Self::Preview => "PREVIEW",
        }
    }

    pub fn default_limit(&self) -> Option<usize> {
        match self {
            Self::Editor => None,
            Self::Preview => Some(1000),
        }
    }
}

impl fmt::Display for QueryPurpose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for QueryPurpose {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "EDITOR" => Ok(Self::Editor),
            "PREVIEW" => Ok(Self::Preview),
            other => Err(format!("Unknown query purpose: '{other}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_purpose_properties() {
        assert_eq!(
            "EDITOR".parse::<QueryPurpose>().unwrap(),
            QueryPurpose::Editor
        );
        assert_eq!(
            "preview".parse::<QueryPurpose>().unwrap(),
            QueryPurpose::Preview
        );
        assert_eq!(QueryPurpose::Editor.default_limit(), None);
        assert_eq!(QueryPurpose::Preview.default_limit(), Some(1000));
    }
}
