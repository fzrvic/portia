use std::{sync::Arc, time::Duration};
use uuid::Uuid;

use super::model::{validate_sql, QueryExecution};
use super::repository::{PostgresQueryExecutionRepository, QueryExecutionRepository};
use crate::query_execution::workflow::QueryWorkflowLauncher;
use crate::temporal::{
    task_identity::DurableTaskKind,
    workflow_execution::{WorkflowCanceller, WorkflowStatusDescriber},
};

/// Retry persisted cancellations if the immediate Temporal signal was lost.
pub async fn reconcile_rust_query_cancellations(
    repository: &PostgresQueryExecutionRepository,
    temporal: &(impl WorkflowStatusDescriber + WorkflowCanceller),
) -> Result<(), String> {
    let queries = repository.pending_rust_cancellations().await?;
    let reconcile = |id| async move {
        let workflow_id = DurableTaskKind::QueryExecution.format_workflow_id(id);
        let status = temporal.describe_workflow(&workflow_id).await?.status;
        if status.is_terminal() {
            repository.cancel_execution(id).await
        } else {
            temporal.cancel_workflow(&workflow_id).await
        }
    };
    use futures_util::{stream, StreamExt};
    stream::iter(queries)
        .map(|id| async move {
            if let Ok(Err(error)) = tokio::time::timeout(Duration::from_secs(3), reconcile(id)).await {
                tracing::debug!(%id, %error, "Could not reconcile Rust query cancellation");
            }
        })
        .buffer_unordered(8)
        .for_each(|()| async {})
        .await;
    Ok(())
}

#[derive(Clone)]
pub struct QueryExecutionService {
    query_execution_repo: Arc<dyn QueryExecutionRepository>,
    workflow_launcher: Option<Arc<dyn QueryWorkflowLauncher>>,
}

pub type QueryExecutionApplicationService = QueryExecutionService;

impl QueryExecutionService {
    pub fn new(query_execution_repo: Arc<dyn QueryExecutionRepository>) -> Self {
        Self {
            query_execution_repo,
            workflow_launcher: None,
        }
    }

    pub fn with_launcher(
        query_execution_repo: Arc<dyn QueryExecutionRepository>,
        workflow_launcher: Arc<dyn QueryWorkflowLauncher>,
    ) -> Self {
        Self {
            query_execution_repo,
            workflow_launcher: Some(workflow_launcher),
        }
    }

    pub async fn submit_query(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecution, String> {
        self.submit_query_with_id(
            Uuid::new_v4(),
            workspace_id,
            environment_id,
            provider,
            db_path,
            sql,
            purpose,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn submit_query_with_id(
        &self,
        execution_id: Uuid,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecution, String> {
        let provider = provider.parse::<crate::environments::ProviderType>()?;
        let provider = provider.as_str();
        let valid_sql = validate_sql(sql)?;
        let job = self
            .query_execution_repo
            .submit(
                execution_id,
                workspace_id,
                environment_id,
                provider,
                db_path,
                &valid_sql,
                purpose,
            )
            .await?;

        Ok(job)
    }

    pub async fn list_executions(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, String> {
        self.query_execution_repo.list(workspace_id).await
    }

    pub async fn get_execution(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String> {
        self.query_execution_repo.get(workspace_id, job_id).await
    }

    pub async fn ensure_execution(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<QueryExecution, String> {
        self.query_execution_repo
            .get(workspace_id, job_id)
            .await?
            .ok_or_else(|| "Query job not found".to_string())
    }

    pub async fn get_result(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, String> {
        self.query_execution_repo.result(workspace_id, job_id).await
    }

    pub async fn cancel_execution(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecution>, String> {
        self.query_execution_repo.cancel(workspace_id, job_id).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    use super::QueryExecutionService;
    use crate::query_execution::model::{QueryExecution, QueryExecutionTask};
    use crate::query_execution::repository::QueryExecutionRepository;
    use crate::query_execution::workflow::QueryWorkflowLauncher;

    #[derive(Default)]
    struct MockQueryExecutionRepository {
        executions: Mutex<Vec<QueryExecution>>,
    }

    #[async_trait::async_trait]
    impl QueryExecutionRepository for MockQueryExecutionRepository {
        async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, String> {
            Ok(self
                .executions
                .lock()
                .unwrap()
                .iter()
                .filter(|e| e.workspace_id == workspace_id)
                .cloned()
                .collect())
        }

        async fn get(
            &self,
            workspace_id: Uuid,
            job_id: Uuid,
        ) -> Result<Option<QueryExecution>, String> {
            Ok(self
                .executions
                .lock()
                .unwrap()
                .iter()
                .find(|e| e.workspace_id == workspace_id && e.id == job_id)
                .cloned())
        }

        async fn result(
            &self,
            workspace_id: Uuid,
            job_id: Uuid,
        ) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, String> {
            let executions = self.executions.lock().unwrap();
            let exec = executions
                .iter()
                .find(|e| e.workspace_id == workspace_id && e.id == job_id);
            Ok(exec.map(|e| (e.status.clone(), Some(serde_json::json!([])), None)))
        }

        async fn cancel(
            &self,
            workspace_id: Uuid,
            job_id: Uuid,
        ) -> Result<Option<QueryExecution>, String> {
            let mut executions = self.executions.lock().unwrap();
            if let Some(exec) = executions
                .iter_mut()
                .find(|e| e.workspace_id == workspace_id && e.id == job_id)
            {
                exec.status = "CANCELLED".to_string();
                exec.cancel_requested = true;
                Ok(Some(exec.clone()))
            } else {
                Ok(None)
            }
        }

        async fn submit(
            &self,
            execution_id: Uuid,
            workspace_id: Uuid,
            environment_id: Uuid,
            _provider: &str,
            _db_path: &str,
            sql: &str,
            purpose: &str,
        ) -> Result<QueryExecution, String> {
            let record = QueryExecution {
                id: execution_id,
                workspace_id,
                environment_id: Some(environment_id),
                query_engine_id: None,
                sql_text: sql.to_string(),
                purpose: purpose.to_string(),
                status: "QUEUED".to_string(),
                execution_time_ms: None,
                row_count: None,
                error_message: None,
                cancel_requested: false,
                executed_at: chrono::Utc::now(),
                started_at: None,
                completed_at: None,
            };
            self.executions.lock().unwrap().push(record.clone());
            Ok(record)
        }

        async fn find_task(
            &self,
            execution_id: Uuid,
        ) -> Result<Option<QueryExecutionTask>, String> {
            let executions = self.executions.lock().unwrap();
            Ok(executions
                .iter()
                .find(|e| e.id == execution_id)
                .map(|e| QueryExecutionTask {
                    id: e.id,
                    workspace_id: e.workspace_id,
                    environment_provider: Some("duckdb".to_string()),
                    environment_db_path: Some("/tmp/db.duckdb".to_string()),
                    sql_text: e.sql_text.clone(),
                    status: e.status.clone(),
                    cancel_requested: e.cancel_requested,
                }))
        }

        async fn get_result_value(
            &self,
            execution_id: Uuid,
        ) -> Result<Option<serde_json::Value>, String> {
            let executions = self.executions.lock().unwrap();
            Ok(executions
                .iter()
                .find(|e| e.id == execution_id)
                .map(|_| serde_json::json!([])))
        }

        async fn start_execution(&self, execution_id: Uuid) -> Result<(), String> {
            let mut executions = self.executions.lock().unwrap();
            if let Some(exec) = executions.iter_mut().find(|e| e.id == execution_id) {
                exec.status = "RUNNING".to_string();
            }
            Ok(())
        }

        async fn complete_execution(
            &self,
            execution_id: Uuid,
            status: &str,
            _result: Option<serde_json::Value>,
            error_message: Option<&str>,
        ) -> Result<(), String> {
            let mut executions = self.executions.lock().unwrap();
            if let Some(exec) = executions.iter_mut().find(|e| e.id == execution_id) {
                exec.status = status.to_string();
                exec.error_message = error_message.map(|s| s.to_string());
            }
            Ok(())
        }

        async fn cancel_execution(&self, execution_id: Uuid) -> Result<(), String> {
            let mut executions = self.executions.lock().unwrap();
            if let Some(exec) = executions.iter_mut().find(|e| e.id == execution_id) {
                exec.status = "CANCELLED".to_string();
                exec.cancel_requested = true;
            }
            Ok(())
        }

        async fn fail_execution(
            &self,
            execution_id: Uuid,
            error_message: &str,
        ) -> Result<(), String> {
            let mut executions = self.executions.lock().unwrap();
            if let Some(exec) = executions.iter_mut().find(|e| e.id == execution_id) {
                exec.status = "FAILED".to_string();
                exec.error_message = Some(error_message.to_string());
            }
            Ok(())
        }

        async fn prune_historical(&self, _workspace_id: Uuid) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn query_execution_service_lists_gets_and_cancels() {
        let repo = Arc::new(MockQueryExecutionRepository::default());
        let service = QueryExecutionService::new(repo.clone());
        let workspace_id = Uuid::new_v4();
        let env_id = Uuid::new_v4();

        let job = repo
            .submit(
                Uuid::new_v4(),
                workspace_id,
                env_id,
                "DUCKDB",
                "/tmp/duck.db",
                "SELECT 42",
                "EDITOR",
            )
            .await
            .unwrap();

        let list = service.list_executions(workspace_id).await.unwrap();
        assert_eq!(list.len(), 1);

        let fetched = service
            .ensure_execution(workspace_id, job.id)
            .await
            .unwrap();
        assert_eq!(fetched.id, job.id);

        let cancelled = service
            .cancel_execution(workspace_id, job.id)
            .await
            .unwrap();
        assert!(cancelled.is_some());
        assert_eq!(cancelled.unwrap().status, "CANCELLED");
    }

    #[tokio::test]
    async fn query_execution_service_cancels_running_query() {
        let repo = Arc::new(MockQueryExecutionRepository::default());
        let service = QueryExecutionService::new(repo.clone());
        let workspace_id = Uuid::new_v4();
        let env_id = Uuid::new_v4();

        let job = repo
            .submit(
                Uuid::new_v4(),
                workspace_id,
                env_id,
                "DUCKDB",
                "/tmp/duck.db",
                "SELECT 42",
                "EDITOR",
            )
            .await
            .unwrap();

        repo.start_execution(job.id).await.unwrap();

        let cancelled = service
            .cancel_execution(workspace_id, job.id)
            .await
            .unwrap();
        assert!(cancelled.is_some());
        let cancelled = cancelled.unwrap();
        assert!(cancelled.cancel_requested);
    }

    #[derive(Default)]
    struct MockQueryLauncher {
        launched: Mutex<Vec<Uuid>>,
    }

    #[async_trait::async_trait]
    impl QueryWorkflowLauncher for MockQueryLauncher {
        async fn start_query_execution(
            &self,
            execution_id: Uuid,
            _workspace_id: Uuid,
            _environment_provider: String,
            _environment_db_path: String,
            _sql_text: String,
            _purpose: String,
        ) -> Result<(), String> {
            self.launched.lock().unwrap().push(execution_id);
            Ok(())
        }
    }

    #[tokio::test]
    async fn sqlite_queries_are_rejected_before_persistence_and_dispatch() {
        let repo = Arc::new(MockQueryExecutionRepository::default());
        let launcher = Arc::new(MockQueryLauncher::default());
        let service = QueryExecutionService::with_launcher(repo.clone(), launcher.clone());
        let error = service
            .submit_query(
                Uuid::new_v4(),
                Uuid::new_v4(),
                "SQLITE",
                "/tmp/legacy.sqlite",
                "SELECT 1",
                "EDITOR",
            )
            .await
            .unwrap_err();
        assert!(error.contains("Unsupported provider"));
        assert!(repo.executions.lock().unwrap().is_empty());
        assert!(launcher.launched.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn query_execution_service_submits_without_direct_workflow_launch() {
        let repo = Arc::new(MockQueryExecutionRepository::default());
        let launcher = Arc::new(MockQueryLauncher::default());
        let service = QueryExecutionService::with_launcher(repo.clone(), launcher.clone());
        let workspace_id = Uuid::new_v4();
        let env_id = Uuid::new_v4();
        let execution_id = Uuid::new_v4();

        let job = service
            .submit_query_with_id(
                execution_id,
                workspace_id,
                env_id,
                "DUCKDB",
                "/tmp/duck.db",
                "SELECT 1",
                "EDITOR",
            )
            .await
            .unwrap();

        assert_eq!(job.id, execution_id);
        assert_eq!(job.status, "QUEUED");
        assert!(launcher.launched.lock().unwrap().is_empty());
    }
}
