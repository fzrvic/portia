//! Dataset aggregate root representing a curated collection of lake tables within a workspace.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use uuid::Uuid;

use crate::domain::datasets::name::DatasetName;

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
    /// Constructs a new Dataset aggregate root, ensuring invariants are met.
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

    /// Update the dataset's descriptive metadata.
    pub fn update_metadata(&mut self, description: Option<String>) {
        self.description = description
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
    }

    /// Rename the dataset.
    pub fn rename(&mut self, new_name: DatasetName) {
        self.name = new_name;
    }

    /// Replace the dataset's member lake tables with a new set.
    pub fn set_table_ids(&mut self, table_ids: Vec<Uuid>) {
        self.lake_table_ids = table_ids.into_iter().collect();
    }

    /// Attach a lake table to the dataset. Returns true if the table was newly inserted.
    pub fn attach_table(&mut self, table_id: Uuid) -> bool {
        self.lake_table_ids.insert(table_id)
    }

    /// Detach a lake table from the dataset. Returns true if the table was present.
    pub fn detach_table(&mut self, table_id: &Uuid) -> bool {
        self.lake_table_ids.remove(table_id)
    }

    /// Whether the dataset includes the specified lake table.
    pub fn contains_table(&self, table_id: &Uuid) -> bool {
        self.lake_table_ids.contains(table_id)
    }

    /// Number of tables in this dataset.
    pub fn table_count(&self) -> usize {
        self.lake_table_ids.len()
    }

    /// Returns a slice/vector of ordered table IDs.
    pub fn table_ids_vec(&self) -> Vec<Uuid> {
        self.lake_table_ids.iter().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            vec![t1, t2, t1], // t1 duplicated
            Utc::now(),
        );

        assert_eq!(ds.table_count(), 2);
        assert_eq!(ds.description.as_deref(), Some("Analytics dataset"));
        assert!(ds.contains_table(&t1));
        assert!(ds.contains_table(&t2));

        let t3 = Uuid::new_v4();
        assert!(ds.attach_table(t3));
        assert!(!ds.attach_table(t3)); // already attached
        assert_eq!(ds.table_count(), 3);

        assert!(ds.detach_table(&t1));
        assert!(!ds.detach_table(&t1));
        assert_eq!(ds.table_count(), 2);
        assert!(!ds.contains_table(&t1));

        ds.rename(DatasetName::new("core_analytics").unwrap());
        assert_eq!(ds.name.as_str(), "core_analytics");
    }
}
