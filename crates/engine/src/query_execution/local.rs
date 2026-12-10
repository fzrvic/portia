//! Local query execution uses the same output contract and injectable SQL driver as hosted execution.
use super::model::QueryOutput;
use crate::{
    local_runtime::{
        model::LocalTask,
        runner::{TaskContext, TaskExecutor, TaskFailure, TaskSuccess},
    },
    sql_engine::SqlEngineDriver,
    workspaces::provisioning::WorkspaceFiles,
};
use std::{sync::Arc, time::Instant};
pub trait LocalQueryDatabase: Send + Sync {
    fn resolve(
        &self,
        workspace: uuid::Uuid,
        environment: uuid::Uuid,
    ) -> Result<std::path::PathBuf, String>;
}
pub struct LocalQueryExecutor {
    environments: Option<Arc<dyn LocalQueryDatabase>>,
    files: Arc<WorkspaceFiles>,
    driver: Arc<dyn SqlEngineDriver>,
}
impl LocalQueryExecutor {
    pub fn new(files: Arc<WorkspaceFiles>, driver: Arc<dyn SqlEngineDriver>) -> Self {
        Self {
            files,
            driver,
            environments: None,
        }
    }
}
impl LocalQueryExecutor {
    pub fn with_environments(mut self, resolver: Arc<dyn LocalQueryDatabase>) -> Self {
        self.environments = Some(resolver);
        self
    }
}
impl TaskExecutor for LocalQueryExecutor {
    fn execute(&self, task: &LocalTask, context: &TaskContext) -> Result<TaskSuccess, TaskFailure> {
        let environment: Option<uuid::Uuid> = serde_json::from_value(
            task.payload
                .get("environment_id")
                .cloned()
                .unwrap_or(serde_json::Value::Null),
        )
        .map_err(|e| e.to_string())?;
        let path = if let Some(environment) = environment {
            self.environments
                .as_ref()
                .ok_or_else(|| "Query environments are unavailable in this runtime".to_string())?
                .resolve(task.workspace_id, environment)?
        } else {
            self.files.database(task.workspace_id)?
        };
        let sql = task.payload["sql"]
            .as_str()
            .ok_or_else(|| "Missing persisted query SQL".to_string())?;
        let started = Instant::now();
        let cancellation = context.cancellation.clone();
        let (columns, rows, truncated) = self.driver.execute_query(
            &path.to_string_lossy(),
            sql,
            Box::new(move |handle| cancellation.register(handle)),
        )?;
        let output = QueryOutput {
            columns,
            row_count: rows.len(),
            rows,
            truncated,
            execution_time_ms: started.elapsed().as_secs_f64() * 1000.0,
        };
        Ok(TaskSuccess::read_only(
            serde_json::to_value(output).map_err(|e| e.to_string())?,
        ))
    }
}
