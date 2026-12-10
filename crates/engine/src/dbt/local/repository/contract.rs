use super::super::model::{LocalProject, LocalRevision, RevisionModel};
use uuid::Uuid;
pub trait LocalDbtRepository: Send + Sync {
    fn create_project(&self, workspace: Uuid, name: &str, now: i64)
        -> Result<LocalProject, String>;
    fn list_projects(&self, workspace: Uuid) -> Result<Vec<LocalProject>, String>;
    fn revision(
        &self,
        workspace: Uuid,
        project: Uuid,
        revision: Option<Uuid>,
    ) -> Result<LocalRevision, String>;
    fn save_model(
        &self,
        workspace: Uuid,
        project: Uuid,
        expected_revision: Option<Uuid>,
        model: RevisionModel,
        now: i64,
    ) -> Result<LocalRevision, String>;
}
