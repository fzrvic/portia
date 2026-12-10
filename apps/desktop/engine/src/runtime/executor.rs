//! Feature registry only. Execution and compensation remain feature-owned.
use portia_engine::{
    local_runtime::{
        model::LocalTask,
        runner::{TaskContext, TaskExecutor, TaskFailure, TaskSuccess},
    },
    query_execution::local::LocalQueryExecutor,
    raw_assets::local_import::LocalSqliteImportExecutor,
    sql_engine::OfflineDuckDbDriver,
    workspaces::provisioning::WorkspaceFiles,
};
use std::sync::Arc;
pub struct WorkspaceExecutor {
    query: LocalQueryExecutor,
    datasets: Option<portia_engine::datasets::local::execution::LocalDatasetExecutor>,
    import: LocalSqliteImportExecutor,
    dbt: portia_engine::dbt::local::execution::LocalDbtExecutor,
}
impl WorkspaceExecutor {
    pub fn new(
        files: Arc<WorkspaceFiles>,
        dbt: portia_engine::dbt::local::execution::LocalDbtExecutor,
        datasets: Option<Arc<portia_engine::datasets::local::service::LocalDatasetService>>,
        environments: Option<Arc<dyn portia_engine::query_execution::local::LocalQueryDatabase>>,
    ) -> Self {
        let query = LocalQueryExecutor::new(files.clone(), Arc::new(OfflineDuckDbDriver));
        let query = if let Some(environments) = environments {
            query.with_environments(environments)
        } else {
            query
        };
        Self {
            query,
            datasets: datasets
                .map(portia_engine::datasets::local::execution::LocalDatasetExecutor::new),
            import: LocalSqliteImportExecutor::new(files),
            dbt,
        }
    }
}
impl TaskExecutor for WorkspaceExecutor {
    fn execute(&self, task: &LocalTask, context: &TaskContext) -> Result<TaskSuccess, TaskFailure> {
        match task.kind.as_str() {
            "dataset_change" => self
                .datasets
                .as_ref()
                .ok_or_else(|| "Datasets are unavailable".to_string())?
                .execute(task, context),
            "query" => self.query.execute(task, context),
            "sqlite_import" => self.import.execute(task, context),
            "dbt_build" => self.dbt.execute(task, context),
            _ => Err(TaskFailure::Permanent(
                "Unsupported persisted local task kind".into(),
            )),
        }
    }
}
