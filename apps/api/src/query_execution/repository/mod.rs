mod execution;
mod pg_execution;
pub(crate) mod pg_operation;

#[cfg(test)]
pub use execution::MockQueryExecutionRepository;

pub use execution::QueryExecutionRepository;

pub use pg_execution::PostgresQueryExecutionRepository;

#[cfg(test)]
mod tests {
    use super::QueryExecutionRepository;
    use crate::query_execution::executor::QueryEngineExecutor;
    use crate::query_execution::workflow::QueryWorkflowLauncher;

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

pub(crate) type QueryExecutionRow = super::model::QueryExecution;

pub(crate) mod pg_events;
