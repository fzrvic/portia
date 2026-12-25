//! Durable task identity and workflow mapping value objects.

use std::{fmt, str::FromStr};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Durable task kind representing asynchronous workload operations in the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DurableTaskKind {
    KaggleRawImport,
    GoogleDriveRawImport,
    UrlRawImport,
    LakeIngestion,
    DatasetReconciliation,
    QueryExecution,
    WorkspaceLakeRefresh,
    DbtMaterialization,
}

impl DurableTaskKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::KaggleRawImport => "kaggle_raw_import",
            Self::GoogleDriveRawImport => "google_drive_raw_import",
            Self::UrlRawImport => "url_raw_import",
            Self::LakeIngestion => "lake_ingestion",
            Self::DatasetReconciliation => "dataset_reconciliation",
            Self::QueryExecution => "query_execution",
            Self::WorkspaceLakeRefresh => "workspace_lake_refresh",
            Self::DbtMaterialization => "dbt_materialization",
        }
    }

    pub fn workflow_prefix(&self) -> &'static str {
        match self {
            Self::KaggleRawImport => "kaggle-import-",
            Self::GoogleDriveRawImport => "google-drive-import-",
            Self::UrlRawImport => "url-import-",
            Self::LakeIngestion => "lake-import-",
            Self::DatasetReconciliation => "dataset-reconciliation-",
            Self::QueryExecution => "query-execution-",
            Self::WorkspaceLakeRefresh => "workspace-lake-refresh-",
            Self::DbtMaterialization => "dbt-materialization-",
        }
    }

    pub fn format_workflow_id(&self, task_id: Uuid) -> String {
        format!("{}{}", self.workflow_prefix(), task_id)
    }

    pub fn parse_workflow_id(workflow_id: &str) -> Result<(Self, Uuid), String> {
        let (kind, id_str) = if let Some(suffix) = workflow_id.strip_prefix("kaggle-import-") {
            (Self::KaggleRawImport, suffix)
        } else if let Some(suffix) = workflow_id.strip_prefix("google-drive-import-") {
            (Self::GoogleDriveRawImport, suffix)
        } else if let Some(suffix) = workflow_id.strip_prefix("url-import-") {
            (Self::UrlRawImport, suffix)
        } else if let Some(suffix) = workflow_id.strip_prefix("lake-import-") {
            (Self::LakeIngestion, suffix)
        } else if let Some(suffix) = workflow_id.strip_prefix("dataset-reconciliation-") {
            (Self::DatasetReconciliation, suffix)
        } else if let Some(suffix) = workflow_id.strip_prefix("query-execution-") {
            (Self::QueryExecution, suffix)
        } else if let Some(suffix) = workflow_id.strip_prefix("workspace-lake-refresh-") {
            (Self::WorkspaceLakeRefresh, suffix)
        } else if let Some(suffix) = workflow_id.strip_prefix("dbt-materialization-") {
            (Self::DbtMaterialization, suffix)
        } else {
            return Err(format!("Unknown or unsupported workflow prefix in: '{workflow_id}'"));
        };

        let task_id = Uuid::parse_str(id_str)
            .map_err(|e| format!("Invalid UUID suffix in workflow ID '{workflow_id}': {e}"))?;
        Ok((kind, task_id))
    }
}

impl fmt::Display for DurableTaskKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for DurableTaskKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "kaggle_raw_import" | "kaggle_import" | "kaggle" => Ok(Self::KaggleRawImport),
            "google_drive_raw_import" | "google_drive_import" | "google_drive" | "google-drive" => {
                Ok(Self::GoogleDriveRawImport)
            }
            "lake_ingestion" | "lake_import" | "lake" => Ok(Self::LakeIngestion),
            "url_raw_import" => Ok(Self::UrlRawImport),
            "dataset_reconciliation" | "dataset" => Ok(Self::DatasetReconciliation),
            "query_execution" | "query" => Ok(Self::QueryExecution),
            "workspace_lake_refresh" | "lake_refresh" => Ok(Self::WorkspaceLakeRefresh),
            "dbt_materialization" | "dbt" => Ok(Self::DbtMaterialization),
            other => Err(format!("Unknown durable task kind: '{other}'")),
        }
    }
}

/// Strongly typed domain value object representing the unique identity of a durable task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DurableTaskId {
    pub kind: DurableTaskKind,
    pub workspace_id: Uuid,
    pub task_id: Uuid,
}

impl DurableTaskId {
    pub fn new(kind: DurableTaskKind, workspace_id: Uuid, task_id: Uuid) -> Self {
        Self {
            kind,
            workspace_id,
            task_id,
        }
    }

    pub fn workflow_id(&self) -> String {
        self.kind.format_workflow_id(self.task_id)
    }

    pub fn parse_workflow_id(workflow_id: &str, workspace_id: Uuid) -> Result<Self, String> {
        let (kind, task_id) = DurableTaskKind::parse_workflow_id(workflow_id)?;
        Ok(Self::new(kind, workspace_id, task_id))
    }
}

impl fmt::Display for DurableTaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.kind, self.workspace_id, self.task_id)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn test_durable_task_kind_mapping_and_parsing() {
        let all_kinds = [
            (DurableTaskKind::KaggleRawImport, "kaggle_raw_import", "kaggle-import-"),
            (DurableTaskKind::UrlRawImport, "url_raw_import", "url-import-"),
            (DurableTaskKind::GoogleDriveRawImport, "google_drive_raw_import", "google-drive-import-"),
            (DurableTaskKind::LakeIngestion, "lake_ingestion", "lake-import-"),
            (DurableTaskKind::DatasetReconciliation, "dataset_reconciliation", "dataset-reconciliation-"),
            (DurableTaskKind::QueryExecution, "query_execution", "query-execution-"),
            (DurableTaskKind::WorkspaceLakeRefresh, "workspace_lake_refresh", "workspace-lake-refresh-"),
            (DurableTaskKind::DbtMaterialization, "dbt_materialization", "dbt-materialization-"),
        ];

        let task_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();

        for (kind, expected_str, expected_prefix) in all_kinds {
            assert_eq!(kind.as_str(), expected_str);
            assert_eq!(kind.workflow_prefix(), expected_prefix);
            assert_eq!(kind.to_string(), expected_str);
            assert_eq!(kind.as_str().parse::<DurableTaskKind>().unwrap(), kind);

            let formatted = kind.format_workflow_id(task_id);
            assert_eq!(formatted, format!("{}{}", expected_prefix, task_id));

            let (parsed_kind, parsed_id) = DurableTaskKind::parse_workflow_id(&formatted).unwrap();
            assert_eq!(parsed_kind, kind);
            assert_eq!(parsed_id, task_id);

            let identity = DurableTaskId::new(kind, ws_id, task_id);
            assert_eq!(identity.workflow_id(), formatted);

            let parsed_identity = DurableTaskId::parse_workflow_id(&formatted, ws_id).unwrap();
            assert_eq!(parsed_identity, identity);
        }
    }

    #[test]
    fn test_invalid_workflow_id_parse_rejections() {
        let ws_id = Uuid::new_v4();
        assert!(DurableTaskKind::parse_workflow_id("invalid-prefix-1234").is_err());
        assert!(DurableTaskKind::parse_workflow_id("kaggle-import-not-a-uuid").is_err());
        assert!(DurableTaskKind::parse_workflow_id("").is_err());
        assert!(DurableTaskId::parse_workflow_id("lake-import-xyz", ws_id).is_err());
        assert!("unknown_kind".parse::<DurableTaskKind>().is_err());
    }

    #[test]
    fn test_identity_equality_and_serialization() {
        let ws_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let id1 = DurableTaskId::new(DurableTaskKind::QueryExecution, ws_id, task_id);
        let id2 = DurableTaskId::new(DurableTaskKind::QueryExecution, ws_id, task_id);
        let id3 = DurableTaskId::new(DurableTaskKind::LakeIngestion, ws_id, task_id);

        assert_eq!(id1, id2);
        assert_ne!(id1, id3);

        let json = serde_json::to_string(&id1).unwrap();
        let deserialized: DurableTaskId = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, id1);
    }
}
