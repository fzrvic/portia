use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::shared::job_status::JobStatus;
use crate::shared::schema::{RelationColumn, RelationSchema};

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
        let dataset_name = crate::modules::datasets::model::validate_name(&dataset_name.into())?;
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

/// Enumeration of all producers capable of creating or modifying Lake tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LakeProducerType {
    RawFile,
    Query,
    DbtModel,
    Dataset,
}

impl LakeProducerType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::RawFile => "RAW_FILE",
            Self::Query => "QUERY",
            Self::DbtModel => "DBT_MODEL",
            Self::Dataset => "DATASET",
        }
    }
}

impl fmt::Display for LakeProducerType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for LakeProducerType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "RAW_FILE" | "RAW" => Ok(Self::RawFile),
            "QUERY" | "QUERY_EXECUTION" => Ok(Self::Query),
            "DBT_MODEL" | "DBT" => Ok(Self::DbtModel),
            "DATASET" => Ok(Self::Dataset),
            other => Err(format!("Unknown lake producer type: '{other}'")),
        }
    }
}

/// Rich, strongly typed lineage origin for a Lake table.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LakeProducer {
    RawFile {
        raw_file_id: Uuid,
    },
    QueryExport {
        execution_id: Uuid,
        source_table_name: Option<String>,
    },
    DbtModel {
        project_id: Option<Uuid>,
        model_id: Option<Uuid>,
        revision_id: Option<Uuid>,
        materialization_run_id: Option<Uuid>,
        source_relation: Option<String>,
    },
}

impl LakeProducer {
    pub fn producer_type(&self) -> LakeProducerType {
        match self {
            Self::RawFile { .. } => LakeProducerType::RawFile,
            Self::QueryExport { .. } => LakeProducerType::Query,
            Self::DbtModel { .. } => LakeProducerType::DbtModel,
        }
    }

    pub fn primary_producer_id(&self) -> Option<Uuid> {
        match self {
            Self::RawFile { raw_file_id } => Some(*raw_file_id),
            Self::QueryExport { execution_id, .. } => Some(*execution_id),
            Self::DbtModel { model_id, .. } => *model_id,
        }
    }

    pub fn revision_id(&self) -> Option<Uuid> {
        match self {
            Self::DbtModel { revision_id, .. } => *revision_id,
            _ => None,
        }
    }

    pub fn materialization_run_id(&self) -> Option<Uuid> {
        match self {
            Self::DbtModel {
                materialization_run_id,
                ..
            } => *materialization_run_id,
            _ => None,
        }
    }

    pub fn source_relation(&self) -> Option<&str> {
        match self {
            Self::QueryExport {
                source_table_name, ..
            } => source_table_name.as_deref(),
            Self::DbtModel {
                source_relation, ..
            } => source_relation.as_deref(),
            Self::RawFile { .. } => None,
        }
    }
}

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
    #[allow(clippy::too_many_arguments)]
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
        columns: Vec<RelationColumn>,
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

/// Lake table batch import asynchronous job entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow)]
pub struct LakeImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub raw_file_ids: serde_json::Value,
    pub table_names: serde_json::Value,
    pub created_table_ids: serde_json::Value,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl LakeImportJob {
    pub fn job_status(&self) -> Result<JobStatus, String> {
        self.status.parse()
    }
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

        let membership = DatasetTableMembership::new("sales", table_name).unwrap();
        assert_eq!(membership.dataset_name, "sales");
    }

    #[test]
    fn table_status_and_producer_parsing() {
        assert_eq!(
            "ACTIVE".parse::<LakeTableStatus>().unwrap(),
            LakeTableStatus::Active
        );
        assert_eq!(
            "DELETED".parse::<LakeTableStatus>().unwrap(),
            LakeTableStatus::Deleted
        );
        assert!(LakeTableStatus::Active.is_active());
        assert!(LakeTableStatus::Deleted.is_deleted());

        assert_eq!(
            "RAW_FILE".parse::<LakeProducerType>().unwrap(),
            LakeProducerType::RawFile
        );
        assert_eq!(
            "dbt_model".parse::<LakeProducerType>().unwrap(),
            LakeProducerType::DbtModel
        );
    }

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
        assert_eq!(json["row_count"], 100);
        assert_eq!(json["status"], "ACTIVE");
    }

    #[test]
    fn change_event_and_job_status() {
        let event = LakeChangeEvent::new(
            Uuid::new_v4(),
            Some(Uuid::new_v4()),
            LakeChangeType::Materialized,
            LakeProducerType::DbtModel,
            Some(Uuid::new_v4()),
            None,
            None,
        );
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["change_type"], "MATERIALIZED");
        assert_eq!(value["producer_type"], "DBT_MODEL");

        let job = LakeImportJob {
            id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            workflow_id: "wf-lake-1".to_string(),
            raw_file_ids: serde_json::json!([]),
            table_names: serde_json::json!([]),
            created_table_ids: serde_json::json!([]),
            status: "PROCESSING".to_string(),
            error_message: None,
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: None,
        };
        assert_eq!(job.job_status().unwrap(), JobStatus::Processing);
    }
}
