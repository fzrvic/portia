## Context

See `proposal.md - Why`. Currently, query executions rely on `QueryExecutionRecord` and `QueryExecutionTaskRecord` in `application/ports/query_execution.rs`.

The domain layer must own `QueryExecution` as an aggregate root that guarantees lifecycle transition invariants without depending on Axum, SQLx, or Tokio.

## Goals / Non-Goals

**Goals:**
- Implement `QueryExecution` aggregate root and `QueryExecutionTask` value object in `domain/query_execution/`.
- Encapsulate status transitions (`can_transition_to`), execution duration tracking, and cancellation checks in domain methods.
- Update `QueryExecutionRepository` port to directly operate on `QueryExecution` and `QueryExecutionTask`.
- Update PostgreSQL query execution repository to map directly to domain types.

**Non-Goals:**
- Modifying DuckDB or SQLite query runner execution mechanics.

## Decisions

### Decision 1: QueryExecution Aggregate Root

```rust
pub struct QueryExecution {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Option<Uuid>,
    pub query_engine_id: Option<Uuid>,
    pub sql_text: String,
    pub purpose: QueryPurpose,
    pub status: ExecutionStatus,
    pub execution_time_ms: Option<f64>,
    pub row_count: Option<i32>,
    pub error_message: Option<String>,
    pub cancel_requested: bool,
    pub executed_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl QueryExecution {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        environment_id: Option<Uuid>,
        query_engine_id: Option<Uuid>,
        sql_text: &str,
        purpose: QueryPurpose,
        executed_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        let valid_sql = validate_sql(sql_text)?;
        Ok(Self {
            id,
            workspace_id,
            environment_id,
            query_engine_id,
            sql_text: valid_sql,
            purpose,
            status: ExecutionStatus::Queued,
            execution_time_ms: None,
            row_count: None,
            error_message: None,
            cancel_requested: false,
            executed_at,
            started_at: None,
            completed_at: None,
        })
    }

    pub fn start(&mut self, started_at: DateTime<Utc>) -> Result<(), String> {
        if !self.status.can_transition_to(ExecutionStatus::Running) {
            return Err(format!("Cannot start query in status: {}", self.status));
        }
        self.status = ExecutionStatus::Running;
        self.started_at = Some(started_at);
        Ok(())
    }

    pub fn complete(&mut self, row_count: usize, execution_time_ms: f64, completed_at: DateTime<Utc>) -> Result<(), String> {
        if !self.status.can_transition_to(ExecutionStatus::Completed) {
            return Err(format!("Cannot complete query in status: {}", self.status));
        }
        self.status = ExecutionStatus::Completed;
        self.row_count = Some(row_count as i32);
        self.execution_time_ms = Some(execution_time_ms);
        self.completed_at = Some(completed_at);
        Ok(())
    }

    pub fn fail(&mut self, error_message: &str, completed_at: DateTime<Utc>) -> Result<(), String> {
        if !self.status.can_transition_to(ExecutionStatus::Failed) {
            return Err(format!("Cannot fail query in status: {}", self.status));
        }
        self.status = ExecutionStatus::Failed;
        self.error_message = Some(error_message.to_string());
        self.completed_at = Some(completed_at);
        Ok(())
    }

    pub fn request_cancellation(&mut self) -> Result<(), String> {
        if self.status.is_terminal() {
            return Err("Cannot cancel a completed query".to_string());
        }
        self.cancel_requested = true;
        Ok(())
    }
}
```

### Decision 2: Direct Domain QueryExecutionRepository Port

```rust
#[async_trait::async_trait]
pub trait QueryExecutionRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecution>, String>;
    async fn find(
        &self,
        workspace_id: Uuid,
        execution_id: Uuid,
    ) -> Result<Option<QueryExecution>, String>;
    async fn find_by_id(&self, execution_id: Uuid) -> Result<Option<QueryExecution>, String>;
    async fn create(
        &self,
        workspace_id: Uuid,
        environment_id: Option<Uuid>,
        query_engine_id: Option<Uuid>,
        sql_text: &str,
        purpose: &str,
    ) -> Result<QueryExecution, String>;
    async fn find_task(&self, execution_id: Uuid) -> Result<Option<QueryExecutionTask>, String>;
    async fn complete(&self, execution_id: Uuid, output: &QueryOutput) -> Result<(), String>;
    async fn fail(&self, execution_id: Uuid, error_message: &str) -> Result<(), String>;
    async fn request_cancel(&self, execution_id: Uuid) -> Result<bool, String>;
}
```

## Risks / Trade-offs

- **[Risk]** Updating references across runners and route endpoints.  
  *Mitigation*: Provide transitional type aliases (`pub type QueryExecutionRecord = QueryExecution;`, etc.) in `application::ports::query_execution`.
