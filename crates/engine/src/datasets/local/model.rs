use serde::{Deserialize, Serialize};
use uuid::Uuid;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDataset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub revision: i64,
    pub table_ids: Vec<Uuid>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalEnvironment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub revision: i64,
    pub dataset_ids: Vec<Uuid>,
    pub state: String,
    pub applied_source_revision: Option<i64>,
    pub applied_snapshot_id: Option<i64>,
    pub error: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DatasetMutation {
    CreateDataset {
        id: Uuid,
        name: String,
        table_ids: Vec<Uuid>,
    },
    UpdateDataset {
        id: Uuid,
        expected_revision: i64,
        table_ids: Vec<Uuid>,
    },
    DeleteDataset {
        id: Uuid,
        expected_revision: i64,
    },
    CreateEnvironment {
        id: Uuid,
        name: String,
        dataset_ids: Vec<Uuid>,
    },
    UpdateEnvironment {
        id: Uuid,
        expected_revision: i64,
        dataset_ids: Vec<Uuid>,
    },
}
/// Dataset names become query schemas. Reserve engine/system schemas uniformly.
pub fn dataset_name(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty()
        || value.len() > 63
        || !value.as_bytes()[0].is_ascii_alphabetic()
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || [
            "main",
            "temp",
            "information_schema",
            "pg_catalog",
            "dbt_output",
        ]
        .contains(&value.to_ascii_lowercase().as_str())
        || value.to_ascii_lowercase().starts_with("portia")
    {
        return Err(
            "Dataset name must be an identifier of at most 63 characters, outside system schemas"
                .into(),
        );
    }
    Ok(value.to_string())
}
pub fn unique_ids(ids: &[Uuid]) -> Result<(), String> {
    if ids.len() > 100
        || ids.iter().any(Uuid::is_nil)
        || ids.iter().collect::<std::collections::HashSet<_>>().len() != ids.len()
    {
        return Err("Select at most 100 distinct non-nil IDs".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_selections_are_validated() {
        for bad in [
            "",
            "main",
            "INFORMATION_SCHEMA",
            "pg_catalog",
            "portia_meta",
            "has space",
            "_private",
            "1x",
        ] {
            assert!(dataset_name(bad).is_err(), "{bad}")
        }
        assert_eq!(dataset_name(" Sales_2026 ").unwrap(), "Sales_2026");
        let id = Uuid::new_v4();
        assert!(unique_ids(&[id, id]).is_err());
        assert!(unique_ids(&[Uuid::nil()]).is_err());
        assert!(unique_ids(&[]).is_ok());
    }
}
