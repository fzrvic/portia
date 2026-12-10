use super::super::model::{LocalWorkspace, LocalWorkspaceState};
use uuid::Uuid;
pub trait LocalWorkspaceRepository: Send + Sync {
    fn insert(&self, workspace: &LocalWorkspace) -> Result<(), String>;
    fn list(&self) -> Result<Vec<LocalWorkspace>, String>;
    fn get(&self, id: Uuid) -> Result<LocalWorkspace, String>;
    fn transition(
        &self,
        id: Uuid,
        expected: LocalWorkspaceState,
        target: LocalWorkspaceState,
        error: Option<&str>,
    ) -> Result<(), String>;
    fn recover(&self) -> Result<(), String>;
}
