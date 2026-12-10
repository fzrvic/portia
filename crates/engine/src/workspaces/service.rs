use super::{
    model::{validate_workspace_name, LocalWorkspace, LocalWorkspaceState},
    provisioning::WorkspaceProvisioner,
    repository::LocalWorkspaceRepository,
};
use std::sync::Arc;
use uuid::Uuid;
#[derive(Clone)]
pub struct LocalWorkspaceService {
    repository: Arc<dyn LocalWorkspaceRepository>,
    provisioner: Arc<dyn WorkspaceProvisioner>,
}
impl LocalWorkspaceService {
    pub fn new(
        repository: Arc<dyn LocalWorkspaceRepository>,
        provisioner: Arc<dyn WorkspaceProvisioner>,
    ) -> Self {
        Self {
            repository,
            provisioner,
        }
    }
    pub fn create(&self, name: &str, now: i64) -> Result<LocalWorkspace, String> {
        let name = validate_workspace_name(name)?;
        let mut workspace = LocalWorkspace {
            id: Uuid::new_v4(),
            name,
            state: LocalWorkspaceState::Provisioning,
            error: None,
            created_at: now,
        };
        self.repository.insert(&workspace)?;
        if let Err(error) = self.provisioner.provision(workspace.id) {
            self.repository.transition(
                workspace.id,
                LocalWorkspaceState::Provisioning,
                LocalWorkspaceState::Failed,
                Some(&error),
            )?;
            return Err(error);
        }
        self.repository.transition(
            workspace.id,
            LocalWorkspaceState::Provisioning,
            LocalWorkspaceState::Ready,
            None,
        )?;
        workspace.state = LocalWorkspaceState::Ready;
        Ok(workspace)
    }
    pub fn require_ready(&self, id: Uuid) -> Result<LocalWorkspace, String> {
        let workspace = self.repository.get(id)?;
        if workspace.state != LocalWorkspaceState::Ready {
            return Err("Local workspace is not ready".into());
        }
        Ok(workspace)
    }
    pub fn list(&self) -> Result<Vec<LocalWorkspace>, String> {
        self.repository.list()
    }
}
