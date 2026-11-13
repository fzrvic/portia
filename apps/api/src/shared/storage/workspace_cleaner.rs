use uuid::Uuid;

use crate::modules::workspaces::cleanup::WorkspaceStorageCleaner;
use crate::{
    modules::workspaces::model::WorkspaceDeletionInventory as WorkspaceFilesRecord,
    shared::{
        sql_engine::lake,
        storage::{local_raw as raw, object_storage},
    },
};

#[derive(Default, Clone)]
pub struct LocalAndObjectWorkspaceCleaner;

impl LocalAndObjectWorkspaceCleaner {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait::async_trait]
impl WorkspaceStorageCleaner for LocalAndObjectWorkspaceCleaner {
    async fn cleanup_workspace_storage(
        &self,
        workspace_id: Uuid,
        files: &WorkspaceFilesRecord,
    ) -> Result<(), String> {
        for &asset_id in &files.raw_asset_ids {
            raw::delete_asset(asset_id).await?;
            let _ = tokio::fs::remove_dir_all(raw::raw_dir(asset_id)).await;
        }

        let lake_dir = lake::LakeCatalog::new(workspace_id)
            .catalog_path()
            .parent()
            .map(|p| p.to_owned())
            .unwrap_or_else(|| {
                std::path::PathBuf::from(format!("./data/lake_storage/{workspace_id}"))
            });
        let _ = tokio::fs::remove_dir_all(lake_dir).await;

        object_storage::delete_prefix(&format!("lake/{workspace_id}")).await?;

        for &environment_id in &files.environment_ids {
            let _ = tokio::fs::remove_dir_all(format!("./data/env_storage/{environment_id}")).await;
            let _ = tokio::fs::remove_dir_all(format!(
                "./data/env_storage/repository/environments/{environment_id}"
            ))
            .await;
        }

        Ok(())
    }
}
