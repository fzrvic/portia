//! LakeTable aggregate root and imported table definitions.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::{
    data_schema::RelationSchema,
    lake::{
        name::{DatasetTableMembership, LakeTableName},
        origin::LakeProducer,
        status::LakeTableStatus,
    },
};

/// LakeTable aggregate root representing a governed Parquet-backed analytical table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LakeTable {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: LakeTableName,
    pub schema: RelationSchema,
    pub origin: LakeProducer,
    pub row_count: i64,
    pub status: LakeTableStatus,
    pub created_at: DateTime<Utc>,
}

impl Serialize for LakeTable {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("LakeTable", 9)?;
        state.serialize_field("id", &self.id)?;
        state.serialize_field("workspace_id", &self.workspace_id)?;
        state.serialize_field(
            "raw_file_id",
            &match &self.origin {
                LakeProducer::RawFile { raw_file_id } => Some(*raw_file_id),
                _ => None,
            },
        )?;
        state.serialize_field("source_table_name", &self.origin.source_relation())?;
        state.serialize_field("name", &self.name)?;
        state.serialize_field("row_count", &self.row_count)?;
        state.serialize_field("schema_json", &self.schema_json())?;
        state.serialize_field("status", &self.status.to_string())?;
        state.serialize_field("created_at", &self.created_at)?;
        state.end()
    }
}

impl LakeTable {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        name: LakeTableName,
        schema: RelationSchema,
        origin: LakeProducer,
        row_count: i64,
        status: LakeTableStatus,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            workspace_id,
            name,
            schema,
            origin,
            row_count,
            status,
            created_at,
        }
    }

    /// Verifies whether the lake table can safely be deleted given its active dataset memberships.
    pub fn can_delete(&self, active_memberships: &[DatasetTableMembership]) -> Result<(), String> {
        let matching: Vec<&str> = active_memberships
            .iter()
            .filter(|m| m.table_name == self.name)
            .map(|m| m.dataset_name.as_str())
            .collect();

        if !matching.is_empty() {
            return Err(format!(
                "Cannot delete lake table '{}' because it is referenced by dataset(s): {}",
                self.name,
                matching.join(", ")
            ));
        }

        Ok(())
    }

    pub fn schema_json(&self) -> serde_json::Value {
        self.schema.lake_schema_json()
    }
}

/// Representation of an imported Lake table with its discovered schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedLakeTable {
    pub name: LakeTableName,
    pub schema: RelationSchema,
    pub source_relation: Option<String>,
}

impl ImportedLakeTable {
    pub fn new(
        name: LakeTableName,
        row_count: i64,
        columns: Vec<crate::domain::data_schema::RelationColumn>,
        source_relation: Option<String>,
    ) -> Result<Self, String> {
        let schema = RelationSchema::new(name.as_str(), row_count, columns)?;
        Ok(Self {
            name,
            schema,
            source_relation,
        })
    }

    pub fn row_count(&self) -> i64 {
        self.schema.row_count
    }

    pub fn schema_json(&self) -> serde_json::Value {
        self.schema.lake_schema_json()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::data_schema::RelationColumn;

    #[test]
    fn constructs_lake_table_and_verifies_deletion_guard() {
        let id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let name = LakeTableName::new("orders").unwrap();
        let schema = RelationSchema::new(
            name.as_str(),
            100,
            vec![RelationColumn::new("id", "BIGINT").unwrap()],
        )
        .unwrap();
        let origin = LakeProducer::RawFile {
            raw_file_id: Uuid::new_v4(),
        };

        let table = LakeTable::new(
            id,
            ws_id,
            name.clone(),
            schema,
            origin,
            100,
            LakeTableStatus::Active,
            Utc::now(),
        );

        assert_eq!(table.row_count, 100);
        assert!(table.can_delete(&[]).is_ok());

        let active_membership = DatasetTableMembership::new("sales", name).unwrap();
        assert!(table.can_delete(&[active_membership]).is_err());

        let json = serde_json::to_value(&table).unwrap();
        assert_eq!(json["name"], "orders");
        assert_eq!(json["rowCount"], serde_json::Value::Null); // row_count
        assert_eq!(json["row_count"], 100);
        assert_eq!(json["status"], "ACTIVE");
        assert!(json["schema_json"].is_array());
    }
}
