//! Import execution owns its transaction and committed-write semantics.
use crate::{
    local_runtime::{
        model::LocalTask,
        runner::{TaskContext, TaskExecutor, TaskFailure, TaskSuccess},
    },
    sql_engine::EngineInterrupt,
    sqlite_import::import_table_with_hook,
    workspaces::provisioning::WorkspaceFiles,
};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};
pub struct LocalSqliteImportExecutor {
    files: Arc<WorkspaceFiles>,
}
impl LocalSqliteImportExecutor {
    pub fn new(files: Arc<WorkspaceFiles>) -> Self {
        Self { files }
    }
}
impl TaskExecutor for LocalSqliteImportExecutor {
    fn execute(&self, task: &LocalTask, context: &TaskContext) -> Result<TaskSuccess, TaskFailure> {
        let path = self.files.database(task.workspace_id)?;
        let source: PathBuf =
            serde_json::from_value(task.payload["source"].clone()).map_err(|e| e.to_string())?;
        let table = task.payload["table"]
            .as_str()
            .ok_or_else(|| "Missing persisted import table".to_string())?;
        context.checkpoint(json!({"phase":"importing","table":table}))?;
        let connection = duckdb::Connection::open(&path).map_err(|e| e.to_string())?;
        context
            .cancellation
            .register(EngineInterrupt::DuckDb(connection.interrupt_handle()));
        let count = import_table_with_hook(
            &source,
            table,
            &connection,
            || context.cancellation.is_cancelled(),
            |connection, count| {
                crate::sql_engine::local_changes::append(
                    connection,
                    task.id,
                    table,
                    "sqlite_import",
                    &json!({"imported_rows":count,"table":table}),
                )?;
                Ok(())
            },
        )?;
        Ok(TaskSuccess::committed(
            json!({"imported_rows":count,"table":table}),
        ))
    }
}

/// Runs before generic recovery so a committed import cannot become interrupted.
pub fn reconcile(
    tasks: &dyn crate::local_runtime::repository::TaskRepository,
    files: &WorkspaceFiles,
) -> Result<(), String> {
    for task in tasks.in_progress("sqlite_import")? {
        let connection = duckdb::Connection::open(files.database(task.workspace_id)?)
            .map_err(|e| e.to_string())?;
        if let Some(change) = crate::sql_engine::local_changes::receipt(&connection, task.id)? {
            if change.kind != "sqlite_import"
                || Some(change.relation.as_str()) != task.payload["table"].as_str()
            {
                return Err("Import receipt does not match the persisted task".into());
            }
            tasks.finish(
                task.id,
                crate::job_status::JobStatus::Completed,
                Some(change.result),
                None,
                false,
                crate::local_runtime::metadata::now_millis(),
            )?;
        }
    }
    Ok(())
}
