mod execution;
mod executor;
mod pg_execution;
mod workflow;

#[cfg(test)]
pub use execution::MockQueryExecutionRepository;
pub use execution::QueryExecutionRepository;
#[cfg(test)]
pub use executor::MockQueryEngineExecutor;
pub use executor::QueryEngineExecutor;
pub use pg_execution::PostgresQueryExecutionRepository;
pub use workflow::QueryWorkflowLauncher;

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

pub(crate) type QueryExecutionRow = super::model::QueryExecution;
