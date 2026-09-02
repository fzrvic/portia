//! Lake table producer origin and lineage domain models.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn producer_type_parsing_and_display() {
        assert_eq!(
            "RAW_FILE".parse::<LakeProducerType>().unwrap(),
            LakeProducerType::RawFile
        );
        assert_eq!(
            "query".parse::<LakeProducerType>().unwrap(),
            LakeProducerType::Query
        );
        assert_eq!(
            "dbt_model".parse::<LakeProducerType>().unwrap(),
            LakeProducerType::DbtModel
        );
        assert_eq!(LakeProducerType::RawFile.to_string(), "RAW_FILE");
    }

    #[test]
    fn producer_origin_accessors() {
        let file_id = Uuid::new_v4();
        let raw_origin = LakeProducer::RawFile {
            raw_file_id: file_id,
        };
        assert_eq!(raw_origin.producer_type(), LakeProducerType::RawFile);
        assert_eq!(raw_origin.primary_producer_id(), Some(file_id));
        assert_eq!(raw_origin.revision_id(), None);

        let exec_id = Uuid::new_v4();
        let query_origin = LakeProducer::QueryExport {
            execution_id: exec_id,
            source_table_name: Some("staging.users".to_string()),
        };
        assert_eq!(query_origin.producer_type(), LakeProducerType::Query);
        assert_eq!(query_origin.primary_producer_id(), Some(exec_id));
        assert_eq!(query_origin.source_relation(), Some("staging.users"));
    }
}
