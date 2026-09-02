//! Typed events describing Lake catalog changes that require reconciliation.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::LakeProducerType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LakeChangeType {
    Created,
    Replaced,
    Deleted,
    Materialized,
    DatasetMembershipChanged,
}

impl LakeChangeType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "CREATED",
            Self::Replaced => "REPLACED",
            Self::Deleted => "DELETED",
            Self::Materialized => "MATERIALIZED",
            Self::DatasetMembershipChanged => "DATASET_MEMBERSHIP_CHANGED",
        }
    }
}

impl fmt::Display for LakeChangeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LakeChangeType {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_uppercase().as_str() {
            "CREATED" => Ok(Self::Created),
            "REPLACED" => Ok(Self::Replaced),
            "DELETED" => Ok(Self::Deleted),
            "MATERIALIZED" => Ok(Self::Materialized),
            "DATASET_MEMBERSHIP_CHANGED" => Ok(Self::DatasetMembershipChanged),
            other => Err(format!("Unknown lake change type: '{other}'")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LakeChangeEvent {
    pub workspace_id: Uuid,
    pub lake_table_id: Option<Uuid>,
    pub change_type: LakeChangeType,
    pub producer_type: LakeProducerType,
    pub producer_id: Option<Uuid>,
    pub producer_revision_id: Option<Uuid>,
    pub materialization_run_id: Option<Uuid>,
}

impl LakeChangeEvent {
    pub fn new(
        workspace_id: Uuid,
        lake_table_id: Option<Uuid>,
        change_type: LakeChangeType,
        producer_type: LakeProducerType,
        producer_id: Option<Uuid>,
        producer_revision_id: Option<Uuid>,
        materialization_run_id: Option<Uuid>,
    ) -> Self {
        Self {
            workspace_id,
            lake_table_id,
            change_type,
            producer_type,
            producer_id,
            producer_revision_id,
            materialization_run_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_type_parses_and_serializes_with_its_database_value() {
        assert_eq!("replaced".parse(), Ok(LakeChangeType::Replaced));
        assert!("unknown".parse::<LakeChangeType>().is_err());
        assert_eq!(
            serde_json::to_string(&LakeChangeType::Deleted).unwrap(),
            "\"DELETED\""
        );
    }

    #[test]
    fn event_serializes_typed_change_and_producer_metadata() {
        let event = LakeChangeEvent::new(
            Uuid::new_v4(),
            Some(Uuid::new_v4()),
            LakeChangeType::Materialized,
            LakeProducerType::DbtModel,
            Some(Uuid::new_v4()),
            Some(Uuid::new_v4()),
            Some(Uuid::new_v4()),
        );

        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["change_type"], "MATERIALIZED");
        assert_eq!(value["producer_type"], "DBT_MODEL");
    }
}
