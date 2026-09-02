//! Dataset reconciliation and lifecycle operations.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

use crate::domain::datasets::name::DatasetName;

/// Strongly typed dataset lifecycle operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DatasetOperation {
    Create {
        name: DatasetName,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    },
    Update {
        name: Option<DatasetName>,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    },
    Delete,
}

impl DatasetOperation {
    pub fn operation_name(&self) -> &'static str {
        match self {
            Self::Create { .. } => "CREATE",
            Self::Update { .. } => "UPDATE",
            Self::Delete => "DELETE",
        }
    }

    pub fn lake_table_ids(&self) -> &[Uuid] {
        match self {
            Self::Create { lake_table_ids, .. } | Self::Update { lake_table_ids, .. } => {
                lake_table_ids.as_slice()
            }
            Self::Delete => &[],
        }
    }
}

impl fmt::Display for DatasetOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.operation_name())
    }
}

/// Operation type tag representation for database storage and wire formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum DatasetOperationKind {
    Create,
    Update,
    Delete,
}

impl DatasetOperationKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Create => "CREATE",
            Self::Update => "UPDATE",
            Self::Delete => "DELETE",
        }
    }
}

impl fmt::Display for DatasetOperationKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for DatasetOperationKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "CREATE" => Ok(Self::Create),
            "UPDATE" => Ok(Self::Update),
            "DELETE" => Ok(Self::Delete),
            other => Err(format!("Unknown dataset operation kind: '{other}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_name_and_table_accessors() {
        let table_id = Uuid::new_v4();
        let create_op = DatasetOperation::Create {
            name: DatasetName::new("orders").unwrap(),
            description: Some("Customer orders".to_string()),
            lake_table_ids: vec![table_id],
        };
        assert_eq!(create_op.operation_name(), "CREATE");
        assert_eq!(create_op.lake_table_ids(), &[table_id]);
        assert_eq!(create_op.to_string(), "CREATE");

        let delete_op = DatasetOperation::Delete;
        assert_eq!(delete_op.operation_name(), "DELETE");
        assert!(delete_op.lake_table_ids().is_empty());
    }

    #[test]
    fn operation_kind_parsing_and_display() {
        assert_eq!(
            "CREATE".parse::<DatasetOperationKind>().unwrap(),
            DatasetOperationKind::Create
        );
        assert_eq!(
            "update".parse::<DatasetOperationKind>().unwrap(),
            DatasetOperationKind::Update
        );
        assert_eq!(
            "DELETE".parse::<DatasetOperationKind>().unwrap(),
            DatasetOperationKind::Delete
        );
        assert!("invalid".parse::<DatasetOperationKind>().is_err());
    }
}
