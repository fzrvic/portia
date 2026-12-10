//! Feature-owned publication around source mutations. Source commit always wins
//! cancellation; a failed projection queues an idempotent reconciliation task.
use super::service::LocalCatalogService;
use crate::local_runtime::{
    metadata::now_millis,
    model::{LocalTask, RecoveryMode},
    repository::TaskRepository,
    runner::{TaskContext, TaskExecutor, TaskFailure, TaskSuccess},
};
use serde_json::json;
use std::sync::Arc;
pub struct CatalogPublicationExecutor {
    inner: Arc<dyn TaskExecutor>,
    catalog: Arc<LocalCatalogService>,
    tasks: Arc<dyn TaskRepository>,
}
impl CatalogPublicationExecutor {
    pub fn new(
        inner: Arc<dyn TaskExecutor>,
        catalog: Arc<LocalCatalogService>,
        tasks: Arc<dyn TaskRepository>,
    ) -> Self {
        Self {
            inner,
            catalog,
            tasks,
        }
    }
}
impl TaskExecutor for CatalogPublicationExecutor {
    fn execute(&self, task: &LocalTask, context: &TaskContext) -> Result<TaskSuccess, TaskFailure> {
        if task.kind == "reconcile_catalog" {
            return self
                .catalog
                .reconcile(task.workspace_id, &context.cancellation)
                .map(|publication| TaskSuccess::committed(json!({"publication":publication})))
                .map_err(TaskFailure::Retryable);
        }
        if !matches!(
            task.kind.as_str(),
            "sqlite_import" | "dbt_build" | "dataset_change"
        ) {
            return self.inner.execute(task, context);
        }
        if task.kind != "dataset_change" {
            self.catalog.mark_pending(task.workspace_id)?;
        }
        let mut result = self.inner.execute(task, context);
        if let Err(error) = self
            .catalog
            .reconcile(task.workspace_id, &context.cancellation)
        {
            let queued = self.tasks.enqueue(
                task.workspace_id,
                "reconcile_catalog",
                json!({}),
                RecoveryMode::RetrySafe,
                3,
                now_millis(),
            );
            if let Ok(success) = &mut result {
                success.value["publication_pending"] = json!(true);
                success.value["publication_error"] = json!(error);
                if let Err(error) = queued {
                    success.value["recovery_error"] = json!(error);
                }
            }
        }
        result
    }
}
