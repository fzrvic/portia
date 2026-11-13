use super::super::model::QueryEngineError;
use super::super::model::QueryOutput;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait QueryEngineExecutor: Send + Sync {
    async fn execute_query(
        &self,
        provider: &str,
        db_path: &str,
        sql: &str,
        cancellation: Option<Box<dyn crate::shared::temporal::TaskCancellation>>,
    ) -> Result<QueryOutput, QueryEngineError>;
}
