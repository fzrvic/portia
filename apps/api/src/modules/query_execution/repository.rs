use chrono::Utc;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::model::{
    CancellationOutcome, QueryEngineError, QueryExecution, QueryExecutionTask, QueryOutput,
};

pub(crate) type QueryExecutionRow = QueryExecution;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait QueryExecutionRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, String>;
    async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String>;
    async fn result(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, String>;
    async fn cancel(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String>;
    async fn submit(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecution, String>;
    async fn find_task(
        &self,
        execution_id: Uuid,
    ) -> Result<Option<QueryExecutionTask>, String>;
    async fn get_result_value(
        &self,
        execution_id: Uuid,
    ) -> Result<Option<serde_json::Value>, String>;
    async fn start_execution(&self, execution_id: Uuid) -> Result<(), String>;
    async fn complete_execution(
        &self,
        execution_id: Uuid,
        status: &str,
        result: Option<serde_json::Value>,
        error_message: Option<&str>,
    ) -> Result<(), String>;
    async fn cancel_execution(&self, execution_id: Uuid) -> Result<(), String>;
    async fn fail_execution(&self, execution_id: Uuid, error_message: &str) -> Result<(), String>;
    async fn prune_historical(&self, workspace_id: Uuid) -> Result<(), String>;
}

#[async_trait::async_trait]
pub trait QueryWorkflowLauncher: Send + Sync {
    async fn start_query_execution(
        &self,
        execution_id: Uuid,
        workspace_id: Uuid,
        environment_provider: String,
        environment_db_path: String,
        sql_text: String,
        purpose: String,
    ) -> Result<(), String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait QueryEngineExecutor: Send + Sync {
    async fn execute_query(
        &self,
        provider: &str,
        db_path: &str,
        sql: &str,
        cancellation: Option<Box<dyn crate::application::ports::task::TaskCancellation>>,
    ) -> Result<QueryOutput, QueryEngineError>;
}

#[derive(Clone)]
pub struct PostgresQueryExecutionRepository {
    pool: PgPool,
}

impl PostgresQueryExecutionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl QueryExecutionRepository for PostgresQueryExecutionRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, String> {
        sqlx::query_as::<_, QueryExecution>(
            "SELECT * FROM query_executions WHERE workspace_id = $1 AND purpose = 'EDITOR' ORDER BY executed_at DESC LIMIT 50",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String> {
        sqlx::query_as::<_, QueryExecution>(
            "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn result(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, String> {
        sqlx::query_as(
            "SELECT status, result, error_message FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn cancel(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String> {
        let mut transaction = self.pool.begin().await.map_err(|e| e.to_string())?;
        let current = sqlx::query_as::<_, QueryExecution>(
            "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2 FOR UPDATE",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;

        let Some(mut execution) = current else {
            return Ok(None);
        };

        let outcome = execution.request_cancellation(Utc::now());

        let updated = match outcome {
            CancellationOutcome::CancelledImmediate => {
                sqlx::query_as::<_, QueryExecution>(
                    "UPDATE query_executions SET status = 'CANCELLED', cancel_requested = true, error_message = $2, completed_at = $3 WHERE id = $1 RETURNING *",
                )
                .bind(job_id)
                .bind(&execution.error_message)
                .bind(execution.completed_at)
                .fetch_one(&mut *transaction)
                .await
                .map_err(|e| e.to_string())?
            }
            CancellationOutcome::CancelRequested => {
                sqlx::query_as::<_, QueryExecution>(
                    "UPDATE query_executions SET cancel_requested = true WHERE id = $1 RETURNING *",
                )
                .bind(job_id)
                .fetch_one(&mut *transaction)
                .await
                .map_err(|e| e.to_string())?
            }
            CancellationOutcome::AlreadyTerminal => execution,
        };

        transaction.commit().await.map_err(|e| e.to_string())?;
        notify_query(&self.pool, job_id).await;
        Ok(Some(updated))
    }

    async fn submit(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecution, String> {
        let engine = sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM query_engines WHERE workspace_id = $1 LIMIT 1",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        let row = sqlx::query_as::<_, QueryExecution>(
            "INSERT INTO query_executions (workspace_id, environment_id, query_engine_id, sql_text, purpose, status, cancel_requested, environment_provider, environment_db_path) VALUES ($1, $2, $3, $4, $5, 'QUEUED', false, $6, $7) RETURNING *",
        )
        .bind(workspace_id)
        .bind(environment_id)
        .bind(engine)
        .bind(sql)
        .bind(purpose)
        .bind(provider)
        .bind(db_path)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, row.id).await;
        Ok(row)
    }

    async fn find_task(
        &self,
        execution_id: Uuid,
    ) -> Result<Option<QueryExecutionTask>, String> {
        #[derive(Debug, FromRow)]
        struct TaskRow {
            id: Uuid,
            workspace_id: Uuid,
            environment_provider: Option<String>,
            environment_db_path: Option<String>,
            sql_text: String,
            status: String,
            cancel_requested: bool,
        }

        let row = sqlx::query_as::<_, TaskRow>(
            "SELECT id, workspace_id, environment_provider, environment_db_path, sql_text, status, cancel_requested FROM query_executions WHERE id = $1",
        )
        .bind(execution_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(|r| QueryExecutionTask {
            id: r.id,
            workspace_id: r.workspace_id,
            environment_provider: r.environment_provider,
            environment_db_path: r.environment_db_path,
            sql_text: r.sql_text,
            status: r.status,
            cancel_requested: r.cancel_requested,
        }))
    }

    async fn get_result_value(
        &self,
        execution_id: Uuid,
    ) -> Result<Option<serde_json::Value>, String> {
        sqlx::query_scalar("SELECT result FROM query_executions WHERE id = $1")
            .bind(execution_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    async fn start_execution(&self, execution_id: Uuid) -> Result<(), String> {
        sqlx::query(
            "UPDATE query_executions SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), error_message = NULL WHERE id = $1",
        )
        .bind(execution_id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, execution_id).await;
        Ok(())
    }

    async fn complete_execution(
        &self,
        execution_id: Uuid,
        status: &str,
        result: Option<serde_json::Value>,
        error_message: Option<&str>,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE query_executions SET status = $2, result = $3, error_message = $4, completed_at = NOW() WHERE id = $1",
        )
        .bind(execution_id)
        .bind(status)
        .bind(result)
        .bind(error_message)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, execution_id).await;
        Ok(())
    }

    async fn cancel_execution(&self, execution_id: Uuid) -> Result<(), String> {
        sqlx::query(
            "UPDATE query_executions SET status = 'CANCELLED', error_message = 'Query cancelled', completed_at = NOW() WHERE id = $1",
        )
        .bind(execution_id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, execution_id).await;
        Ok(())
    }

    async fn fail_execution(&self, execution_id: Uuid, error_message: &str) -> Result<(), String> {
        sqlx::query(
            "UPDATE query_executions SET status = 'FAILED', error_message = $2, completed_at = NOW() WHERE id = $1 AND status NOT IN ('COMPLETED', 'CANCELLED')",
        )
        .bind(execution_id)
        .bind(error_message)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        notify_query(&self.pool, execution_id).await;
        Ok(())
    }

    async fn prune_historical(&self, workspace_id: Uuid) -> Result<(), String> {
        sqlx::query(
            "DELETE FROM query_executions WHERE id IN (SELECT id FROM query_executions WHERE workspace_id = $1 AND status IN ('COMPLETED', 'FAILED', 'CANCELLED') ORDER BY executed_at DESC OFFSET 100)",
        )
        .bind(workspace_id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(())
    }
}

async fn notify_query(pool: &PgPool, execution_id: Uuid) {
    let _ = sqlx::query("SELECT pg_notify('query_execution_events', $1)")
        .bind(execution_id.to_string())
        .execute(pool)
        .await;
}

#[cfg(test)]
mod tests {
    use super::{QueryEngineExecutor, QueryExecutionRepository, QueryWorkflowLauncher};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_repo(_: Option<&dyn QueryExecutionRepository>) {}
        fn accepts_launcher(_: Option<&dyn QueryWorkflowLauncher>) {}
        fn accepts_executor(_: Option<&dyn QueryEngineExecutor>) {}
        accepts_repo(None);
        accepts_launcher(None);
        accepts_executor(None);
    }
}
