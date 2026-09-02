use std::sync::Arc;

use uuid::Uuid;

use crate::application::{
    ports::{
        query_execution::{QueryEngineExecutor, QueryExecutionRepository, QueryOutput},
        task::TaskContext,
    },
    workload_limiter::LimitedWorkloadService,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct QueryExecutionCommand {
    pub execution_id: Uuid,
    pub workspace_id: Uuid,
    pub environment_provider: String,
    pub environment_db_path: String,
    pub sql_text: String,
    pub purpose: String,
}

impl QueryExecutionCommand {
    pub fn new(
        execution_id: Uuid,
        workspace_id: Uuid,
        environment_provider: impl Into<String>,
        environment_db_path: impl Into<String>,
        sql_text: impl Into<String>,
        purpose: impl Into<String>,
    ) -> Result<Self, String> {
        let environment_provider = environment_provider.into();
        let environment_db_path = environment_db_path.into();
        let sql_text = sql_text.into();
        let purpose = purpose.into();

        if execution_id.is_nil() {
            return Err("Execution ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if environment_provider.trim().is_empty() {
            return Err("Environment provider cannot be empty".to_string());
        }
        if environment_db_path.trim().is_empty() {
            return Err("Environment database path cannot be empty".to_string());
        }
        if sql_text.trim().is_empty() {
            return Err("SQL text cannot be empty".to_string());
        }
        if purpose.trim().is_empty() {
            return Err("Query purpose cannot be empty".to_string());
        }

        Ok(Self {
            execution_id,
            workspace_id,
            environment_provider,
            environment_db_path,
            sql_text,
            purpose,
        })
    }
}

#[derive(Debug, Clone)]
pub struct QueryExecutionRunResult {
    pub execution_id: Uuid,
    pub columns: Vec<String>,
    pub rows: Vec<serde_json::Value>,
    pub row_count: usize,
    pub execution_time_ms: f64,
    pub truncated: bool,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct QueryExecutionRunnerService {
    executions: Arc<dyn QueryExecutionRepository>,
    engine: Arc<dyn QueryEngineExecutor>,
    workload: LimitedWorkloadService,
}

impl QueryExecutionRunnerService {
    pub fn new(
        executions: Arc<dyn QueryExecutionRepository>,
        engine: Arc<dyn QueryEngineExecutor>,
        workload: LimitedWorkloadService,
    ) -> Self {
        Self {
            executions,
            engine,
            workload,
        }
    }

    pub async fn run(
        &self,
        execution_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<QueryExecutionRunResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_inner(execution_id, context).await {
            Ok(output) => Ok(output),
            Err(error) => {
                let _ = self.executions.fail_execution(execution_id, &error).await;
                Err(error)
            }
        }
    }

    async fn run_inner(
        &self,
        execution_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<QueryExecutionRunResult, String> {
        let input = self
            .executions
            .find_task(execution_id)
            .await?
            .ok_or_else(|| "Query execution not found".to_string())?;

        if input.status == "COMPLETED" {
            let value = self
                .executions
                .get_result_value(execution_id)
                .await?
                .ok_or_else(|| "Completed query result value not found".to_string())?;
            let result: QueryOutput =
                serde_json::from_value(value).map_err(|error| error.to_string())?;
            return Ok(Self::output(execution_id, result));
        }
        if input.cancel_requested || context.is_cancelled() {
            return Err("Query cancelled".to_string());
        }
        self.executions.start_execution(execution_id).await?;

        let result = self
            .engine
            .execute_query(
                input
                    .environment_provider
                    .as_deref()
                    .ok_or_else(|| "Query provider is not configured".to_string())?,
                input
                    .environment_db_path
                    .as_deref()
                    .ok_or_else(|| "Query database path is not configured".to_string())?,
                &input.sql_text,
                Some(context.cancellation()),
            )
            .await;

        if context.is_cancelled() {
            self.executions.cancel_execution(execution_id).await?;
            return Err("Query cancelled".to_string());
        }
        let (status, result, error) = match result {
            Ok(result) => ("COMPLETED", Some(result), None),
            Err(error) => ("FAILED", None, Some(error)),
        };
        let result_json = result
            .as_ref()
            .map(|result| serde_json::to_value(result).map_err(|error| error.to_string()))
            .transpose()?;

        self.executions
            .complete_execution(
                execution_id,
                status,
                result_json,
                error.as_ref().map(|error| error.message.as_str()),
            )
            .await?;
        let _ = self.executions.prune_historical(input.workspace_id).await;
        Ok(match result {
            Some(result) => Self::output(execution_id, result),
            None => QueryExecutionRunResult {
                execution_id,
                columns: vec![],
                rows: vec![],
                row_count: 0,
                execution_time_ms: error.as_ref().map_or(0.0, |error| error.execution_time_ms),
                truncated: false,
                error: error.map(|error| error.message),
            },
        })
    }

    pub async fn run_command(
        &self,
        command: QueryExecutionCommand,
        context: &dyn TaskContext,
    ) -> Result<QueryExecutionRunResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_command_inner(command.clone(), context).await {
            Ok(output) => Ok(output),
            Err(error) => {
                let _ = self.executions.fail_execution(command.execution_id, &error).await;
                Err(error)
            }
        }
    }

    async fn run_command_inner(
        &self,
        command: QueryExecutionCommand,
        context: &dyn TaskContext,
    ) -> Result<QueryExecutionRunResult, String> {
        let execution_id = command.execution_id;
        if let Ok(Some(input)) = self.executions.find_task(execution_id).await {
            if input.status == "COMPLETED" {
                let value = self
                    .executions
                    .get_result_value(execution_id)
                    .await?
                    .ok_or_else(|| "Completed query result value not found".to_string())?;
                let result: QueryOutput =
                    serde_json::from_value(value).map_err(|error| error.to_string())?;
                return Ok(Self::output(execution_id, result));
            }
            if input.cancel_requested || context.is_cancelled() {
                return Err("Query cancelled".to_string());
            }
        } else if context.is_cancelled() {
            return Err("Query cancelled".to_string());
        }

        self.executions.start_execution(execution_id).await?;

        let result = self
            .engine
            .execute_query(
                &command.environment_provider,
                &command.environment_db_path,
                &command.sql_text,
                Some(context.cancellation()),
            )
            .await;

        if context.is_cancelled() {
            self.executions.cancel_execution(execution_id).await?;
            return Err("Query cancelled".to_string());
        }
        let (status, result, error) = match result {
            Ok(result) => ("COMPLETED", Some(result), None),
            Err(error) => ("FAILED", None, Some(error)),
        };

        let result_json = result
            .as_ref()
            .map(|result| serde_json::to_value(result).map_err(|error| error.to_string()))
            .transpose()?;

        self.executions
            .complete_execution(
                execution_id,
                status,
                result_json,
                error.as_ref().map(|error| error.message.as_str()),
            )
            .await?;
        let _ = self.executions.prune_historical(command.workspace_id).await;
        Ok(match result {
            Some(result) => Self::output(execution_id, result),
            None => QueryExecutionRunResult {
                execution_id,
                columns: vec![],
                rows: vec![],
                row_count: 0,
                execution_time_ms: error.as_ref().map_or(0.0, |error| error.execution_time_ms),
                truncated: false,
                error: error.map(|error| error.message),
            },
        })
    }

    fn output(execution_id: Uuid, result: QueryOutput) -> QueryExecutionRunResult {
        QueryExecutionRunResult {
            execution_id,
            columns: result.columns,
            rows: result.rows,
            row_count: result.row_count,
            execution_time_ms: result.execution_time_ms,
            truncated: result.truncated,
            error: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use serde_json::json;
    use uuid::Uuid;

    use crate::application::{
        ports::{
            query_execution::{
                MockQueryEngineExecutor, MockQueryExecutionRepository, QueryEngineError,
                QueryExecutionTaskRecord, QueryOutput,
            },
            task::{TaskContext, UncancellableTask},
            workload_limiter::{WorkloadClass, WorkloadLimiter, WorkloadPermit},
        },
        workload_limiter::LimitedWorkloadService,
    };

    use super::QueryExecutionRunnerService;

    struct Permit;
    impl WorkloadPermit for Permit {}
    struct Unlimited;
    #[async_trait::async_trait]
    impl WorkloadLimiter for Unlimited {
        async fn acquire(&self, _: WorkloadClass) -> Result<Box<dyn WorkloadPermit>, String> {
            Ok(Box::new(Permit))
        }
    }

    struct CancelledTask;
    impl TaskContext for CancelledTask {
        fn is_cancelled(&self) -> bool {
            true
        }
        fn heartbeat(&self) {}
    }

    fn service(
        repo: MockQueryExecutionRepository,
        engine: MockQueryEngineExecutor,
    ) -> QueryExecutionRunnerService {
        QueryExecutionRunnerService::new(
            Arc::new(repo),
            Arc::new(engine),
            LimitedWorkloadService::new(Arc::new(Unlimited), WorkloadClass::Query),
        )
    }

    #[tokio::test]
    async fn persists_a_successful_engine_result_and_prunes_history() {
        let execution_id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let mut repo = MockQueryExecutionRepository::new();
        repo.expect_find_task().returning(move |_| {
            Box::pin(async move {
                Ok(Some(QueryExecutionTaskRecord {
                    id: execution_id,
                    workspace_id,
                    environment_provider: Some("DUCKDB".into()),
                    environment_db_path: Some("/tmp/query.duckdb".into()),
                    sql_text: "select 1".into(),
                    status: "QUEUED".into(),
                    cancel_requested: false,
                }))
            })
        });
        repo.expect_start_execution()
            .returning(|_| Box::pin(async { Ok(()) }));
        repo.expect_complete_execution()
            .returning(|_, _, _, _| Box::pin(async { Ok(()) }));
        repo.expect_prune_historical()
            .withf(move |id| *id == workspace_id)
            .returning(|_| Box::pin(async { Ok(()) }));
        let mut engine = MockQueryEngineExecutor::new();
        engine.expect_execute_query().returning(|_, _, _, _| {
            Box::pin(async {
                Ok(QueryOutput {
                    columns: vec!["value".into()],
                    rows: vec![json!([1])],
                    row_count: 1,
                    execution_time_ms: 3.0,
                    truncated: false,
                })
            })
        });

        let output = service(repo, engine)
            .run(execution_id, &UncancellableTask)
            .await
            .unwrap();
        assert_eq!(output.columns, vec!["value"]);
        assert_eq!(output.row_count, 1);
    }

    #[tokio::test]
    async fn recovers_the_durable_result_for_completed_executions() {
        let execution_id = Uuid::new_v4();
        let mut repo = MockQueryExecutionRepository::new();
        repo.expect_find_task().returning(move |_| {
            Box::pin(async move {
                Ok(Some(QueryExecutionTaskRecord {
                    id: execution_id,
                    workspace_id: Uuid::new_v4(),
                    environment_provider: None,
                    environment_db_path: None,
                    sql_text: String::new(),
                    status: "COMPLETED".into(),
                    cancel_requested: false,
                }))
            })
        });
        repo.expect_get_result_value().returning(|_| {
            Box::pin(async {
                Ok(Some(json!({
                    "columns": ["id"], "rows": [[1]], "executionTimeMs": 1.0,
                    "rowCount": 1, "truncated": false
                })))
            })
        });
        let output = service(repo, MockQueryEngineExecutor::new())
            .run(execution_id, &UncancellableTask)
            .await
            .unwrap();
        assert_eq!(output.rows, vec![json!([1])]);
    }

    #[tokio::test]
    async fn records_cancellation_without_starting_the_engine() {
        let execution_id = Uuid::new_v4();
        let mut repo = MockQueryExecutionRepository::new();
        repo.expect_find_task().returning(move |_| {
            Box::pin(async move {
                Ok(Some(QueryExecutionTaskRecord {
                    id: execution_id,
                    workspace_id: Uuid::new_v4(),
                    environment_provider: Some("DUCKDB".into()),
                    environment_db_path: Some("/tmp/query.duckdb".into()),
                    sql_text: "select 1".into(),
                    status: "QUEUED".into(),
                    cancel_requested: false,
                }))
            })
        });
        repo.expect_fail_execution()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let error = service(repo, MockQueryEngineExecutor::new())
            .run(execution_id, &CancelledTask)
            .await
            .unwrap_err();
        assert_eq!(error, "Query cancelled");
    }

    #[tokio::test]
    async fn persists_engine_failures_as_failed_execution_output() {
        let execution_id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let mut repo = MockQueryExecutionRepository::new();
        repo.expect_find_task().returning(move |_| {
            Box::pin(async move {
                Ok(Some(QueryExecutionTaskRecord {
                    id: execution_id,
                    workspace_id,
                    environment_provider: Some("DUCKDB".into()),
                    environment_db_path: Some("/tmp/query.duckdb".into()),
                    sql_text: "select 1".into(),
                    status: "QUEUED".into(),
                    cancel_requested: false,
                }))
            })
        });
        repo.expect_start_execution()
            .returning(|_| Box::pin(async { Ok(()) }));
        repo.expect_complete_execution()
            .withf(|_, status, _, error| status == "FAILED" && *error == Some("engine failed"))
            .returning(|_, _, _, _| Box::pin(async { Ok(()) }));
        repo.expect_prune_historical()
            .returning(|_| Box::pin(async { Ok(()) }));
        let mut engine = MockQueryEngineExecutor::new();
        engine.expect_execute_query().returning(|_, _, _, _| {
            Box::pin(async { Err(QueryEngineError::new("engine failed", 2.0)) })
        });
        let output = service(repo, engine)
            .run(execution_id, &UncancellableTask)
            .await
            .unwrap();
        assert_eq!(output.error.as_deref(), Some("engine failed"));
        assert_eq!(output.execution_time_ms, 2.0);
    }

    #[test]
    fn query_execution_command_validates_inputs() {
        let ws_id = Uuid::new_v4();
        let exec_id = Uuid::new_v4();

        let valid = QueryExecutionCommand::new(
            exec_id,
            ws_id,
            "DUCKDB",
            "/tmp/db.duckdb",
            "SELECT 1",
            "EDITOR",
        );
        assert!(valid.is_ok());

        assert!(QueryExecutionCommand::new(Uuid::nil(), ws_id, "DUCKDB", "/tmp/db", "SELECT 1", "EDITOR").is_err());
        assert!(QueryExecutionCommand::new(exec_id, Uuid::nil(), "DUCKDB", "/tmp/db", "SELECT 1", "EDITOR").is_err());
        assert!(QueryExecutionCommand::new(exec_id, ws_id, "", "/tmp/db", "SELECT 1", "EDITOR").is_err());
        assert!(QueryExecutionCommand::new(exec_id, ws_id, "DUCKDB", "", "SELECT 1", "EDITOR").is_err());
        assert!(QueryExecutionCommand::new(exec_id, ws_id, "DUCKDB", "/tmp/db", "", "EDITOR").is_err());
        assert!(QueryExecutionCommand::new(exec_id, ws_id, "DUCKDB", "/tmp/db", "SELECT 1", "").is_err());
    }

    #[tokio::test]
    async fn run_command_executes_query_successfully() {
        let exec_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let cmd = QueryExecutionCommand::new(
            exec_id,
            ws_id,
            "DUCKDB",
            "/tmp/query.duckdb",
            "SELECT 1",
            "EDITOR",
        ).unwrap();

        let mut repo = MockQueryExecutionRepository::new();
        repo.expect_find_task().returning(|_| Box::pin(async { Ok(None) }));
        repo.expect_start_execution().returning(|_| Box::pin(async { Ok(()) }));
        repo.expect_complete_execution().returning(|_, _, _, _| Box::pin(async { Ok(()) }));
        repo.expect_prune_historical().returning(|_| Box::pin(async { Ok(()) }));

        let mut engine = MockQueryEngineExecutor::new();
        engine.expect_execute_query().returning(|_, _, _, _| {
            Box::pin(async {
                Ok(QueryOutput {
                    columns: vec!["num".into()],
                    rows: vec![json!([1])],
                    row_count: 1,
                    execution_time_ms: 1.5,
                    truncated: false,
                })
            })
        });

        let output = service(repo, engine)
            .run_command(cmd, &UncancellableTask)
            .await
            .unwrap();
        assert_eq!(output.columns, vec!["num"]);
        assert_eq!(output.row_count, 1);
    }
}
