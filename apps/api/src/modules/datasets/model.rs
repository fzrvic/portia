use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::shared::job_status::JobStatus;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DatasetName(String);

impl DatasetName {
    pub fn new(raw: &str) -> Result<Self, String> {
        let name = raw.trim().to_string();
        if name.is_empty() {
            Err("Dataset name is required".to_string())
        } else if name.len() > 255 {
            Err("Dataset name must be 255 characters or shorter".to_string())
        } else {
            Ok(Self(name))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl AsRef<str> for DatasetName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DatasetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for DatasetName {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl TryFrom<String> for DatasetName {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl TryFrom<&str> for DatasetName {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

/// Validates a dataset name string.
pub fn validate_name(name: &str) -> Result<String, String> {
    DatasetName::new(name).map(|n| n.into_inner())
}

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

/// Dataset aggregate root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dataset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: DatasetName,
    pub description: Option<String>,
    #[serde(rename = "table_ids", alias = "lake_table_ids")]
    pub lake_table_ids: BTreeSet<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl Dataset {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        name: DatasetName,
        description: Option<String>,
        table_ids: Vec<Uuid>,
        created_at: DateTime<Utc>,
    ) -> Self {
        let trimmed_desc = description
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
        let lake_table_ids = table_ids.into_iter().collect();

        Self {
            id,
            workspace_id,
            name,
            description: trimmed_desc,
            lake_table_ids,
            created_at,
        }
    }

    pub fn update_metadata(&mut self, description: Option<String>) {
        self.description = description
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
    }

    pub fn rename(&mut self, new_name: DatasetName) {
        self.name = new_name;
    }

    pub fn set_table_ids(&mut self, table_ids: Vec<Uuid>) {
        self.lake_table_ids = table_ids.into_iter().collect();
    }

    pub fn attach_table(&mut self, table_id: Uuid) -> bool {
        self.lake_table_ids.insert(table_id)
    }

    pub fn detach_table(&mut self, table_id: &Uuid) -> bool {
        self.lake_table_ids.remove(table_id)
    }

    pub fn contains_table(&self, table_id: &Uuid) -> bool {
        self.lake_table_ids.contains(table_id)
    }

    pub fn table_count(&self) -> usize {
        self.lake_table_ids.len()
    }

    pub fn table_ids_vec(&self) -> Vec<Uuid> {
        self.lake_table_ids.iter().copied().collect()
    }
}

/// Dataset reconciliation asynchronous job entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow)]
pub struct DatasetReconciliationJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub dataset_id: Uuid,
    pub operation: String,
    pub requested_name: Option<String>,
    pub requested_description: Option<String>,
    pub requested_table_ids: serde_json::Value,
    pub workflow_id: String,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl DatasetReconciliationJob {
    pub fn job_status(&self) -> Result<JobStatus, String> {
        self.status.parse()
    }

    pub fn operation_kind(&self) -> Result<DatasetOperationKind, String> {
        self.operation.parse()
    }

    pub fn to_domain_operation(&self) -> Result<DatasetOperation, String> {
        let kind: DatasetOperationKind = self.operation.parse()?;
        let table_ids: Vec<Uuid> =
            serde_json::from_value(self.requested_table_ids.clone()).unwrap_or_default();
        match kind {
            DatasetOperationKind::Create => {
                let name_str = self
                    .requested_name
                    .as_deref()
                    .ok_or_else(|| "Requested name is required for CREATE operation".to_string())?;
                let name = DatasetName::new(name_str)?;
                Ok(DatasetOperation::Create {
                    name,
                    description: self.requested_description.clone(),
                    lake_table_ids: table_ids,
                })
            }
            DatasetOperationKind::Update => {
                let name = match self.requested_name.as_deref() {
                    Some(n) => Some(DatasetName::new(n)?),
                    None => None,
                };
                Ok(DatasetOperation::Update {
                    name,
                    description: self.requested_description.clone(),
                    lake_table_ids: table_ids,
                })
            }
            DatasetOperationKind::Delete => Ok(DatasetOperation::Delete),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_dataset_name_inputs() {
        assert!(validate_name("").is_err());
        assert!(validate_name("   ").is_err());
        assert!(validate_name(&"a".repeat(256)).is_err());
        assert_eq!(
            validate_name(" marketing_campaign ").unwrap(),
            "marketing_campaign"
        );
    }

    #[test]
    fn constructs_and_manages_dataset_memberships() {
        let id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let t1 = Uuid::new_v4();
        let t2 = Uuid::new_v4();

        let mut ds = Dataset::new(
            id,
            ws_id,
            DatasetName::new("analytics").unwrap(),
            Some("  Analytics dataset  ".to_string()),
            vec![t1, t2, t1],
            Utc::now(),
        );

        assert_eq!(ds.table_count(), 2);
        assert_eq!(ds.description.as_deref(), Some("Analytics dataset"));
        assert!(ds.contains_table(&t1));
        assert!(ds.contains_table(&t2));

        let t3 = Uuid::new_v4();
        assert!(ds.attach_table(t3));
        assert!(!ds.attach_table(t3));
        assert_eq!(ds.table_count(), 3);

        assert!(ds.detach_table(&t1));
        assert!(!ds.detach_table(&t1));
        assert_eq!(ds.table_count(), 2);

        ds.rename(DatasetName::new("core_analytics").unwrap());
        assert_eq!(ds.name.as_str(), "core_analytics");
    }

    #[test]
    fn operation_kind_and_reconciliation_job() {
        assert_eq!(
            "CREATE".parse::<DatasetOperationKind>().unwrap(),
            DatasetOperationKind::Create
        );
        assert_eq!(
            "update".parse::<DatasetOperationKind>().unwrap(),
            DatasetOperationKind::Update
        );
        assert!("invalid".parse::<DatasetOperationKind>().is_err());

        let job = DatasetReconciliationJob {
            id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            dataset_id: Uuid::new_v4(),
            operation: "CREATE".to_string(),
            requested_name: Some("sales".to_string()),
            requested_description: None,
            requested_table_ids: serde_json::json!([]),
            workflow_id: "recon-1".to_string(),
            status: "QUEUED".to_string(),
            error_message: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
        };
        assert_eq!(job.job_status().unwrap(), JobStatus::Queued);
        assert_eq!(job.operation_kind().unwrap(), DatasetOperationKind::Create);
    }
}
