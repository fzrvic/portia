//! Workspace details composite domain model.

use serde::{Deserialize, Serialize};

use super::engine::QueryEngine;
use super::storage::StorageLocation;
use super::workspace::Workspace;

/// Composite view of a workspace and its attached engines and storage configurations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDetails {
    pub workspace: Workspace,
    pub engines: Vec<QueryEngine>,
    pub storages: Vec<StorageLocation>,
}

impl WorkspaceDetails {
    pub fn new(
        workspace: Workspace,
        engines: Vec<QueryEngine>,
        storages: Vec<StorageLocation>,
    ) -> Self {
        Self {
            workspace,
            engines,
            storages,
        }
    }
}
