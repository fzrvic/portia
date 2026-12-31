//! Application port for transactional workflow dispatch outbox.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use crate::temporal::{
    routing::{DispatchOrchestrator, WorkflowRoute, RUST_TASK_QUEUE},
    status::DispatchStatus,
    task_identity::DurableTaskKind,
};

fn default_orchestrator() -> DispatchOrchestrator {
    DispatchOrchestrator::Rust
}

fn default_task_queue() -> String {
    RUST_TASK_QUEUE.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowDispatchEnvelope {
    pub id: Uuid,
    pub task_kind: DurableTaskKind,
    pub task_id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub schema_version: i32,
    #[serde(default = "default_orchestrator")]
    pub orchestrator: DispatchOrchestrator,
    #[serde(default = "default_task_queue")]
    pub task_queue: String,
    pub command_payload: serde_json::Value,
    pub status: DispatchStatus,
    pub attempt: i32,
    pub next_attempt_at: DateTime<Utc>,
    pub leased_until: Option<DateTime<Utc>>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl WorkflowDispatchEnvelope {
    pub fn from_command<C: Serialize>(
        task_kind: DurableTaskKind,
        task_id: Uuid,
        workspace_id: Uuid,
        workflow_id: impl Into<String>,
        command: &C,
    ) -> Result<Self, String> {
        Self::from_command_for_route(
            task_kind,
            task_id,
            workspace_id,
            workflow_id,
            WorkflowRoute::rust(),
            command,
        )
    }

    pub fn from_command_for_route<C: Serialize>(
        task_kind: DurableTaskKind,
        task_id: Uuid,
        workspace_id: Uuid,
        workflow_id: impl Into<String>,
        route: WorkflowRoute,
        command: &C,
    ) -> Result<Self, String> {
        let validated_route = WorkflowRoute::new(route.orchestrator, route.task_queue)?;
        let command_payload = serde_json::to_value(command).map_err(|e| e.to_string())?;
        let now = Utc::now();
        Ok(Self {
            id: Uuid::new_v4(),
            task_kind,
            task_id,
            workspace_id,
            workflow_id: workflow_id.into(),
            schema_version: 1,
            orchestrator: validated_route.orchestrator,
            task_queue: validated_route.task_queue,
            command_payload,
            status: DispatchStatus::Pending,
            attempt: 0,
            next_attempt_at: now,
            leased_until: None,
            error_message: None,
            created_at: now,
            updated_at: now,
        })
    }
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait WorkflowDispatchOutboxRepository: Send + Sync {
    async fn enqueue(&self, envelope: &WorkflowDispatchEnvelope) -> Result<(), String>;
    async fn lease_batch(
        &self,
        orchestrator: DispatchOrchestrator,
        task_queue: &str,
        limit: i64,
        lease_duration_secs: i64,
    ) -> Result<Vec<WorkflowDispatchEnvelope>, String>;
    async fn acknowledge(&self, id: Uuid, attempt: i32) -> Result<(), String>;
    async fn record_retry(
        &self,
        id: Uuid,
        attempt: i32,
        error: &str,
        next_attempt_at: DateTime<Utc>,
    ) -> Result<(), String>;
    async fn fail(&self, id: Uuid, attempt: i32, error: &str) -> Result<(), String>;
    async fn find_by_task(
        &self,
        kind: DurableTaskKind,
        task_id: Uuid,
    ) -> Result<Option<WorkflowDispatchEnvelope>, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkflowLaunchError {
    AlreadyStarted(String),
    Failed(String),
}

impl std::fmt::Display for WorkflowLaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyStarted(msg) => write!(f, "Workflow already started: {msg}"),
            Self::Failed(msg) => write!(f, "Workflow launch failed: {msg}"),
        }
    }
}

impl std::error::Error for WorkflowLaunchError {}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait WorkflowLauncher: Send + Sync {
    async fn launch_workflow(
        &self,
        envelope: &WorkflowDispatchEnvelope,
    ) -> Result<String, WorkflowLaunchError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dispatch_status_formatting_and_envelope_serialization() {
        assert_eq!(DispatchStatus::Pending.as_str(), "PENDING");
        assert_eq!(DispatchStatus::Leased.to_string(), "LEASED");

        let envelope = WorkflowDispatchEnvelope {
            id: Uuid::new_v4(),
            task_kind: DurableTaskKind::QueryExecution,
            task_id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            workflow_id: "query-execution-123".into(),
            schema_version: 1,
            orchestrator: DispatchOrchestrator::Python,
            task_queue: "portia-jobs-py-v1".into(),
            command_payload: serde_json::json!({"sql": "select 1"}),
            status: DispatchStatus::Pending,
            attempt: 0,
            next_attempt_at: Utc::now(),
            leased_until: None,
            error_message: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        let json = serde_json::to_string(&envelope).unwrap();
        let deserialized: WorkflowDispatchEnvelope = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.id, envelope.id);
        assert_eq!(deserialized.task_kind, envelope.task_kind);
        assert_eq!(deserialized.orchestrator, DispatchOrchestrator::Python);
        assert_eq!(deserialized.task_queue, "portia-jobs-py-v1");

        // Backward-compatible deserialization defaults legacy envelopes to Rust-owned.
        let mut legacy_value = serde_json::to_value(&envelope).unwrap();
        legacy_value.as_object_mut().unwrap().remove("orchestrator");
        legacy_value.as_object_mut().unwrap().remove("task_queue");
        let legacy: WorkflowDispatchEnvelope = serde_json::from_value(legacy_value).unwrap();
        assert_eq!(legacy.orchestrator, DispatchOrchestrator::Rust);
        assert_eq!(legacy.task_queue, RUST_TASK_QUEUE);
    }

    #[test]
    fn test_workflow_dispatch_envelope_from_command() {
        let task_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let cmd = crate::temporal::commands::DatasetReconciliationCommand::new(
            task_id,
            ws_id,
            Uuid::new_v4(),
            "CREATE",
            Some("analytics".into()),
            None,
            vec![],
        )
        .unwrap();

        let envelope = WorkflowDispatchEnvelope::from_command(
            DurableTaskKind::DatasetReconciliation,
            task_id,
            ws_id,
            "dataset-reconciliation-123",
            &cmd,
        )
        .unwrap();

        assert!(!envelope.id.is_nil());
        assert_eq!(envelope.task_kind, DurableTaskKind::DatasetReconciliation);
        assert_eq!(envelope.task_id, task_id);
        assert_eq!(envelope.workspace_id, ws_id);
        assert_eq!(envelope.workflow_id, "dataset-reconciliation-123");
        assert_eq!(envelope.schema_version, 1);
        assert_eq!(envelope.orchestrator, DispatchOrchestrator::Rust);
        assert_eq!(envelope.task_queue, RUST_TASK_QUEUE);
        assert_eq!(envelope.status, DispatchStatus::Pending);
        assert_eq!(envelope.attempt, 0);
        assert_eq!(envelope.command_payload["requested_name"], "analytics");

        let py_env = WorkflowDispatchEnvelope::from_command_for_route(
            DurableTaskKind::DatasetReconciliation,
            task_id,
            ws_id,
            "dataset-reconciliation-123",
            WorkflowRoute::python_default(),
            &cmd,
        )
        .unwrap();
        assert_eq!(py_env.orchestrator, DispatchOrchestrator::Python);
        assert_eq!(py_env.task_queue, "portia-jobs-py-v1");

        assert!(WorkflowDispatchEnvelope::from_command_for_route(
            DurableTaskKind::DatasetReconciliation,
            task_id,
            ws_id,
            "dataset-reconciliation-123",
            WorkflowRoute {
                orchestrator: DispatchOrchestrator::Python,
                task_queue: RUST_TASK_QUEUE.into(),
            },
            &cmd,
        )
        .is_err());
    }
}
