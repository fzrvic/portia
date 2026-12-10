use super::{
    model::DatasetMutation, repository::LocalDatasetRepository, service::LocalDatasetService,
};
use crate::{
    job_status::JobStatus,
    local_runtime::{
        metadata::now_millis,
        model::LocalTask,
        repository::TaskRepository,
        runner::{TaskContext, TaskExecutor, TaskFailure, TaskSuccess},
    },
};
use std::sync::Arc;
pub struct LocalDatasetExecutor {
    service: Arc<LocalDatasetService>,
}
impl LocalDatasetExecutor {
    pub fn new(service: Arc<LocalDatasetService>) -> Self {
        Self { service }
    }
}
impl TaskExecutor for LocalDatasetExecutor {
    fn execute(&self, task: &LocalTask, context: &TaskContext) -> Result<TaskSuccess, TaskFailure> {
        let change: DatasetMutation =
            serde_json::from_value(task.payload.clone()).map_err(|e| e.to_string())?;
        self.service
            .apply(task.workspace_id, task.id, &change, &context.cancellation)
            .map(TaskSuccess::committed)
            .map_err(TaskFailure::Permanent)
    }
}
pub fn reconcile(
    tasks: &dyn TaskRepository,
    repository: &dyn LocalDatasetRepository,
) -> Result<(), String> {
    for task in tasks.in_progress("dataset_change")? {
        if let Some(mut result) = repository.receipt(task.workspace_id, task.id)? {
            // Startup separately reconciles every environment's durable data receipt.
            result["publication_pending"] = serde_json::json!(true);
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
