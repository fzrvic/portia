//! Application ports for external workflow execution engine status and cancellation.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WorkflowExecutionStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
    Terminated,
    TimedOut,
    NotFound,
}

impl WorkflowExecutionStatus {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Completed
                | Self::Failed
                | Self::Cancelled
                | Self::Terminated
                | Self::TimedOut
                | Self::NotFound
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowExecutionDesc {
    pub workflow_id: String,
    pub status: WorkflowExecutionStatus,
    pub error_message: Option<String>,
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait WorkflowStatusDescriber: Send + Sync {
    async fn describe_workflow(&self, workflow_id: &str) -> Result<WorkflowExecutionDesc, String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait WorkflowCanceller: Send + Sync {
    async fn cancel_workflow(&self, workflow_id: &str) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workflow_execution_status_properties() {
        assert!(!WorkflowExecutionStatus::Running.is_terminal());
        assert!(WorkflowExecutionStatus::Completed.is_terminal());
        assert!(WorkflowExecutionStatus::Cancelled.is_terminal());
        assert!(WorkflowExecutionStatus::NotFound.is_terminal());
    }
}
