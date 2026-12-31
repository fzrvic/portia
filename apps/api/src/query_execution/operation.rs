use std::{io, time::Duration};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::{
    sync::{watch, Notify},
    time::{self, MissedTickBehavior},
};
use uuid::Uuid;

use super::{
    model::{ExecutionStatus, QueryEngineError, QueryOutput},
    repository::pg_operation::{OperationRow, PostgresQueryOperationRepository},
    runner::{QueryExecutionCommand, QueryExecutionRunnerService},
};
use crate::temporal::{TaskCancellation, TaskContext};

const COMMAND_VERSION: i32 = 1;
const PROBE_INTERVAL: Duration = Duration::from_secs(1);
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const EXECUTION_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Deserialize)]
pub struct SubmitQueryOperation {
    pub command_version: i32,
    pub command: QueryExecutionCommand,
}

#[derive(Debug, Serialize)]
pub struct QueryOperation {
    pub operation_id: Uuid,
    pub status: ExecutionStatus,
    pub heartbeat_at: Option<DateTime<Utc>>,
    pub lease_active: bool,
    pub result: Option<QueryOutput>,
    pub error: Option<String>,
    pub error_time_ms: Option<f64>,
}

#[derive(Debug)]
pub enum OperationError {
    NotFound,
    CommandMismatch,
    Internal(String),
}

impl From<sqlx::Error> for OperationError {
    fn from(error: sqlx::Error) -> Self {
        Self::Internal(error.to_string())
    }
}

#[derive(Clone)]
pub struct QueryOperationService {
    repository: PostgresQueryOperationRepository,
    runner: QueryExecutionRunnerService,
}

impl QueryOperationService {
    pub fn new(pool: PgPool, runner: QueryExecutionRunnerService) -> Self {
        Self {
            repository: PostgresQueryOperationRepository::new(pool),
            runner,
        }
    }

    pub async fn submit(
        &self,
        workspace: Uuid,
        operation: Uuid,
        request: SubmitQueryOperation,
    ) -> Result<QueryOperation, OperationError> {
        let row = self.find(workspace, operation).await?;
        let command = verify_command(&row, workspace, operation, request)?;
        if let Some(attempt) = self.repository.claim(workspace, operation).await? {
            let service = self.clone();
            tokio::spawn(async move {
                if let Err(error) = service.execute(command, attempt).await {
                    tracing::error!(%operation, %error, "private query attempt stopped");
                }
            });
        } else {
            self.repository.cancel(workspace, operation, true).await?;
        }
        self.inspect(workspace, operation).await
    }

    pub async fn inspect(
        &self,
        workspace: Uuid,
        operation: Uuid,
    ) -> Result<QueryOperation, OperationError> {
        let row = self.find(workspace, operation).await?;
        Ok(QueryOperation {
            operation_id: operation,
            status: row.status.parse().map_err(OperationError::Internal)?,
            heartbeat_at: row.heartbeat_at,
            lease_active: row.lease_active,
            result: row
                .result
                .map(serde_json::from_value)
                .transpose()
                .map_err(|error| OperationError::Internal(error.to_string()))?,
            error: row.error_message,
            error_time_ms: row.error_time_ms,
        })
    }

    pub async fn cancel(
        &self,
        workspace: Uuid,
        operation: Uuid,
    ) -> Result<QueryOperation, OperationError> {
        self.find(workspace, operation).await?;
        self.repository.cancel(workspace, operation, false).await?;
        self.inspect(workspace, operation).await
    }

    async fn find(&self, workspace: Uuid, operation: Uuid) -> Result<OperationRow, OperationError> {
        self.repository
            .find(workspace, operation)
            .await?
            .ok_or(OperationError::NotFound)
    }

    async fn execute(
        &self,
        command: QueryExecutionCommand,
        attempt: Uuid,
    ) -> Result<(), sqlx::Error> {
        let operation = command.execution_id;
        let workspace = command.workspace_id;
        let context = OperationContext {
            cancelled: watch::Sender::new(false),
            progress: Notify::new(),
        };
        let query = self.runner.execute_operation(&command, &context);
        tokio::pin!(query);
        let mut interval = time::interval(PROBE_INTERVAL);
        interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let deadline = time::sleep(EXECUTION_TIMEOUT);
        tokio::pin!(deadline);

        let outcome = loop {
            tokio::select! {
                output = &mut query => break output,
                () = &mut deadline => {
                    context.cancelled.send_replace(true);
                    let _ = query.await;
                    break Err(QueryEngineError::new(
                        "Query execution timed out", EXECUTION_TIMEOUT.as_secs_f64() * 1000.0,
                    ));
                }
                _ = interval.tick() => {}
                () = context.progress.notified() => {}
            }
            let renewal =
                time::timeout(PROBE_TIMEOUT, self.repository.renew(operation, attempt)).await;
            let failure = match renewal {
                Ok(Ok(true)) => continue,
                Ok(Ok(false)) => None,
                Ok(Err(error)) => Some(error),
                Err(_) => Some(sqlx::Error::Io(io::ErrorKind::TimedOut.into())),
            };
            context.cancelled.send_replace(true);
            // Keep the workload permit until the blocking engine exits.
            let _ = query.await;
            if let Some(error) = failure {
                return Err(error);
            }
            self.repository.cancel(workspace, operation, true).await?;
            return Ok(());
        };

        if self.repository.finish(operation, attempt, outcome).await? {
            self.runner.prune_historical(workspace).await;
        }
        Ok(())
    }
}

fn verify_command(
    row: &OperationRow,
    workspace: Uuid,
    operation: Uuid,
    request: SubmitQueryOperation,
) -> Result<QueryExecutionCommand, OperationError> {
    if request.command_version != COMMAND_VERSION
        || row.command_version != COMMAND_VERSION
        || request.command.execution_id != operation
        || request.command.workspace_id != workspace
        || serde_json::to_value(&request.command)
            .map_err(|error| OperationError::Internal(error.to_string()))?
            != row.command
    {
        return Err(OperationError::CommandMismatch);
    }
    serde_json::from_value(row.command.clone())
        .map_err(|error| OperationError::Internal(error.to_string()))
}

struct OperationContext {
    cancelled: watch::Sender<bool>,
    progress: Notify,
}

impl TaskContext for OperationContext {
    fn is_cancelled(&self) -> bool {
        *self.cancelled.borrow()
    }

    fn heartbeat(&self) {
        self.progress.notify_one();
    }

    fn cancellation(&self) -> Box<dyn TaskCancellation> {
        Box::new(OperationCancellation(self.cancelled.subscribe()))
    }
}

struct OperationCancellation(watch::Receiver<bool>);

#[async_trait::async_trait]
impl TaskCancellation for OperationCancellation {
    async fn cancelled(mut self: Box<Self>) {
        let _ = self.0.wait_for(|cancelled| *cancelled).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_the_exact_persisted_command_and_scope() {
        let operation = Uuid::new_v4();
        let workspace = Uuid::new_v4();
        let command = QueryExecutionCommand::new(
            operation,
            workspace,
            "DUCKDB",
            "/app/data/env_storage/demo",
            "SELECT 1",
            "EDITOR",
        )
        .unwrap();
        let row = OperationRow {
            status: "QUEUED".into(),
            result: None,
            error_message: None,
            error_time_ms: None,
            heartbeat_at: None,
            lease_active: false,
            command: serde_json::to_value(&command).unwrap(),
            command_version: COMMAND_VERSION,
        };
        let request = |command, command_version| SubmitQueryOperation {
            command_version,
            command,
        };
        assert!(verify_command(&row, workspace, operation, request(command.clone(), 1)).is_ok());
        assert!(matches!(
            verify_command(&row, Uuid::new_v4(), operation, request(command.clone(), 1)),
            Err(OperationError::CommandMismatch)
        ));
        assert!(matches!(
            verify_command(&row, workspace, operation, request(command.clone(), 2)),
            Err(OperationError::CommandMismatch)
        ));
        let mut changed = command;
        changed.sql_text = "SELECT 2".into();
        assert!(matches!(
            verify_command(&row, workspace, operation, request(changed, 1)),
            Err(OperationError::CommandMismatch)
        ));
    }

    #[tokio::test]
    async fn task_cancellation_is_visible_to_existing_and_late_subscribers() {
        let context = OperationContext {
            cancelled: watch::Sender::new(false),
            progress: Notify::new(),
        };
        let signal = context.cancellation();
        context.cancelled.send_replace(true);
        assert!(context.is_cancelled());
        time::timeout(PROBE_INTERVAL, signal.cancelled())
            .await
            .unwrap();
        time::timeout(PROBE_INTERVAL, context.cancellation().cancelled())
            .await
            .unwrap();
    }
}
