//! Workspace deletion inventory domain model.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Collection of raw asset and environment artifact IDs that require storage cleanup upon workspace deletion.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDeletionInventory {
    pub raw_asset_ids: Vec<Uuid>,
    pub environment_ids: Vec<Uuid>,
}

impl WorkspaceDeletionInventory {
    pub fn new(raw_asset_ids: Vec<Uuid>, environment_ids: Vec<Uuid>) -> Self {
        Self {
            raw_asset_ids,
            environment_ids,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.raw_asset_ids.is_empty() && self.environment_ids.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workspace_deletion_inventory() {
        let inv = WorkspaceDeletionInventory::new(vec![Uuid::new_v4()], vec![]);
        assert!(!inv.is_empty());
        assert_eq!(inv.raw_asset_ids.len(), 1);
        assert_eq!(inv.environment_ids.len(), 0);
    }
}
