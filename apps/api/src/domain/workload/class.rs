//! Domain definition of computational workload classes and priority weights.

use std::{fmt, str::FromStr};
use serde::{Deserialize, Serialize};

/// Classification of system workloads for capacity governance and starvation prevention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkloadClass {
    ExternalRawImport,
    Repository,
    Query,
    LakeReconciliation,
    DbtTransformation,
    ControlPlane,
    InteractiveQuery,
}

impl WorkloadClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ExternalRawImport => "external_raw_import",
            Self::Repository => "repository",
            Self::Query => "query",
            Self::LakeReconciliation => "lake_reconciliation",
            Self::DbtTransformation => "dbt_transformation",
            Self::ControlPlane => "control_plane",
            Self::InteractiveQuery => "interactive_query",
        }
    }

    /// Relative priority weight (higher weight gets preferential scheduling / budget).
    pub fn priority_weight(&self) -> u32 {
        match self {
            Self::ControlPlane => 200,
            Self::Query | Self::InteractiveQuery => 100,
            Self::Repository | Self::LakeReconciliation => 50,
            Self::DbtTransformation => 40,
            Self::ExternalRawImport => 30,
        }
    }

    /// Default concurrency limit for this workload class.
    pub fn default_concurrency_limit(&self) -> usize {
        match self {
            Self::ControlPlane => 4,
            Self::Query | Self::InteractiveQuery => 2,
            Self::Repository | Self::LakeReconciliation => 1,
            Self::DbtTransformation => 1,
            Self::ExternalRawImport => 1,
        }
    }
}

impl fmt::Display for WorkloadClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for WorkloadClass {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "external_raw_import" | "raw_import" | "import" => Ok(Self::ExternalRawImport),
            "repository" | "repo" => Ok(Self::Repository),
            "query" => Ok(Self::Query),
            "lake_reconciliation" | "reconciliation" => Ok(Self::LakeReconciliation),
            "dbt_transformation" | "dbt" => Ok(Self::DbtTransformation),
            "control_plane" | "control" => Ok(Self::ControlPlane),
            "interactive_query" | "interactive" => Ok(Self::InteractiveQuery),
            other => Err(format!("Unknown workload class: '{other}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workload_class_properties_and_parsing() {
        assert_eq!(WorkloadClass::Query.as_str(), "query");
        assert_eq!(WorkloadClass::Query.to_string(), "query");
        assert!(WorkloadClass::Query.priority_weight() > WorkloadClass::ExternalRawImport.priority_weight());
        assert!(WorkloadClass::ControlPlane.priority_weight() > WorkloadClass::Query.priority_weight());

        assert_eq!(WorkloadClass::Query.default_concurrency_limit(), 2);
        assert_eq!(WorkloadClass::Repository.default_concurrency_limit(), 1);

        assert_eq!("query".parse::<WorkloadClass>().unwrap(), WorkloadClass::Query);
        assert_eq!("external_raw_import".parse::<WorkloadClass>().unwrap(), WorkloadClass::ExternalRawImport);
        assert_eq!("repository".parse::<WorkloadClass>().unwrap(), WorkloadClass::Repository);
        assert_eq!("dbt".parse::<WorkloadClass>().unwrap(), WorkloadClass::DbtTransformation);
        assert!("unknown".parse::<WorkloadClass>().is_err());
    }
}
