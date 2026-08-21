use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A Lake change reduced to the facts needed to decide refresh impact.
/// Transport and persistence representations are translated at the boundary.
#[derive(Debug, Clone)]
pub struct LakeChange {
    pub lake_table_id: Option<Uuid>,
    pub change_type: String,
}

/// The safe refresh scope derived from a coalesced Lake-change batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LakeRefreshScope {
    /// Membership or deletion changes can remove relations, so rebuild all data.
    FullWorkspace,
    /// Content changes to retained Lake tables only affect datasets using them.
    Tables(Vec<Uuid>),
}

impl LakeRefreshScope {
    pub fn from_changes(changes: impl IntoIterator<Item = LakeChange>) -> Self {
        let mut tables = BTreeSet::new();
        for change in changes {
            // Unknown change types deliberately take the safe full-refresh path.
            if !matches!(
                change.change_type.as_str(),
                "CREATED" | "MATERIALIZED" | "UPDATED"
            ) {
                return Self::FullWorkspace;
            }
            let Some(table_id) = change.lake_table_id else {
                return Self::FullWorkspace;
            };
            tables.insert(table_id);
        }
        if tables.is_empty() {
            Self::FullWorkspace
        } else {
            Self::Tables(tables.into_iter().collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(table_id: Option<Uuid>, change_type: &str) -> LakeChange {
        LakeChange {
            lake_table_id: table_id,
            change_type: change_type.to_string(),
        }
    }

    #[test]
    fn content_changes_coalesce_to_distinct_tables() {
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let scope = LakeRefreshScope::from_changes([
            change(Some(first), "MATERIALIZED"),
            change(Some(first), "UPDATED"),
            change(Some(second), "CREATED"),
        ]);
        assert!(
            matches!(scope, LakeRefreshScope::Tables(ref tables) if tables.len() == 2 && tables.contains(&first) && tables.contains(&second))
        );
    }

    #[test]
    fn membership_deletion_and_unknown_changes_require_full_refresh() {
        let table = Uuid::new_v4();
        for event in [
            change(None, "DATASET_MEMBERSHIP_CHANGED"),
            change(None, "DELETED"),
            change(Some(table), "UNRECOGNIZED"),
        ] {
            assert_eq!(
                LakeRefreshScope::from_changes([event]),
                LakeRefreshScope::FullWorkspace
            );
        }
    }
}
