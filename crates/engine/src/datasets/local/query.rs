use super::repository::LocalDatasetRepository;
use crate::{
    lake::local::repository::CatalogRepository, query_execution::local::LocalQueryDatabase,
    workspaces::provisioning::WorkspaceFiles,
};
use std::{path::PathBuf, sync::Arc};
use uuid::Uuid;
pub struct EnvironmentQueryDatabase {
    repository: Arc<dyn LocalDatasetRepository>,
    catalog: Arc<dyn CatalogRepository>,
    files: Arc<WorkspaceFiles>,
}
impl EnvironmentQueryDatabase {
    pub fn new(
        repository: Arc<dyn LocalDatasetRepository>,
        catalog: Arc<dyn CatalogRepository>,
        files: Arc<WorkspaceFiles>,
    ) -> Self {
        Self {
            repository,
            catalog,
            files,
        }
    }
}
impl LocalQueryDatabase for EnvironmentQueryDatabase {
    fn resolve(&self, workspace: Uuid, environment: Uuid) -> Result<PathBuf, String> {
        let environment = self
            .repository
            .environments(workspace)?
            .into_iter()
            .find(|e| e.id == environment)
            .ok_or("Query environment not found in this workspace")?;
        let status = self.catalog.get(workspace)?;
        let publication = status
            .publication
            .ok_or("Query environment publication is unavailable")?;
        if status.pending
            || environment.state != "READY"
            || environment.applied_snapshot_id != Some(publication.snapshot_id)
            || environment.applied_source_revision != Some(publication.source_revision)
        {
            return Err("Query environment has unapplied changes; wait for materialization".into());
        }
        self.files
            .environment_database(workspace, environment.id, false)
    }
}
