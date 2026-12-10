//! Reconcile committed data before generic task recovery admits more workspace mutations.
use super::{
    model::BuildInput,
    promotion::{LocalDbtPromotion, PromotionIdentity},
    repository::LocalDbtRepository,
};
use crate::{
    job_status::JobStatus,
    local_runtime::{metadata::now_millis, repository::TaskRepository},
    workspaces::provisioning::WorkspaceFiles,
};
pub fn reconcile(
    tasks: &dyn TaskRepository,
    projects: &dyn LocalDbtRepository,
    files: &WorkspaceFiles,
    promotion: &dyn LocalDbtPromotion,
) -> Result<(), String> {
    for task in tasks.in_progress("dbt_build")? {
        let input: BuildInput =
            serde_json::from_value(task.payload.clone()).map_err(|e| e.to_string())?;
        let revision =
            projects.revision(task.workspace_id, input.project_id, Some(input.revision_id))?;
        let model = revision
            .models
            .iter()
            .find(|m| m.id == input.model_id)
            .ok_or("Interrupted dbt model missing from its revision")?;
        let identity = PromotionIdentity {
            task_id: task.id,
            project_id: input.project_id,
            revision_id: input.revision_id,
            model_id: input.model_id,
            model_name: model.name.clone(),
        };
        if let Some(result) = promotion.receipt(&files.database(task.workspace_id)?, &identity)? {
            tasks.finish(
                task.id,
                JobStatus::Completed,
                Some(result),
                None,
                false,
                now_millis(),
            )?;
        }
    }
    Ok(())
}
