use super::{
    model::{BuildInput, LocalProject, LocalRevision, RevisionModel},
    repository::LocalDbtRepository,
};
use crate::{
    dbt::model::DbtTestDefinition,
    local_runtime::{
        metadata::now_millis,
        model::{LocalTask, RecoveryMode},
        repository::TaskRepository,
    },
};
use std::sync::Arc;
use uuid::Uuid;
#[derive(Clone)]
pub struct LocalDbtService {
    repository: Arc<dyn LocalDbtRepository>,
    tasks: Arc<dyn TaskRepository>,
}
impl LocalDbtService {
    pub fn new(repository: Arc<dyn LocalDbtRepository>, tasks: Arc<dyn TaskRepository>) -> Self {
        Self { repository, tasks }
    }
    pub fn list_projects(&self, workspace: Uuid) -> Result<Vec<LocalProject>, String> {
        self.repository.list_projects(workspace)
    }
    pub fn revision(
        &self,
        workspace: Uuid,
        project: Uuid,
        revision: Option<Uuid>,
    ) -> Result<LocalRevision, String> {
        self.repository.revision(workspace, project, revision)
    }
    pub fn create_project(&self, workspace: Uuid, name: &str) -> Result<LocalProject, String> {
        let name = name.trim();
        if name.is_empty() || name.len() > 255 {
            return Err("Project name must be between 1 and 255 characters".into());
        }
        self.repository
            .create_project(workspace, name, now_millis())
    }
    pub fn save_model(
        &self,
        workspace: Uuid,
        project: Uuid,
        expected_revision: Option<Uuid>,
        name: &str,
        sql: &str,
        tests: Vec<DbtTestDefinition>,
    ) -> Result<LocalRevision, String> {
        let model = RevisionModel::validate(name, sql, tests)?;
        self.repository
            .save_model(workspace, project, expected_revision, model, now_millis())
    }
    pub fn build(&self, workspace: Uuid, input: BuildInput) -> Result<LocalTask, String> {
        let revision =
            self.repository
                .revision(workspace, input.project_id, Some(input.revision_id))?;
        if !revision.models.iter().any(|m| m.id == input.model_id) {
            return Err("Model not found in this immutable revision".into());
        }
        let model_name = revision
            .models
            .iter()
            .find(|m| m.id == input.model_id)
            .unwrap()
            .name
            .clone();
        let mut payload = serde_json::to_value(input).map_err(|e| e.to_string())?;
        payload["model_name"] = serde_json::json!(model_name);
        self.tasks.enqueue(
            workspace,
            "dbt_build",
            payload,
            RecoveryMode::Interrupt,
            1,
            now_millis(),
        )
    }
}
