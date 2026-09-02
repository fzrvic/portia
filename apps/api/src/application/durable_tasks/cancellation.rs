use std::sync::Arc;
use tracing::{info, warn};

use crate::application::{
    durable_tasks::DurableTaskId,
    ports::{
        task_projection::{TaskProjectionRepository, TaskProjectionStatus},
        workflow_execution::WorkflowCanceller,
    },
};

#[derive(Clone)]
pub struct DurableTaskCancellationService {
    projections: Arc<dyn TaskProjectionRepository>,
    canceller: Arc<dyn WorkflowCanceller>,
}

impl DurableTaskCancellationService {
    pub fn new(
        projections: Arc<dyn TaskProjectionRepository>,
        canceller: Arc<dyn WorkflowCanceller>,
    ) -> Self {
        Self {
            projections,
            canceller,
        }
    }

    pub async fn cancel_task(&self, identity: DurableTaskId) -> Result<(), String> {
        let projection = self
            .projections
            .find_projection(identity)
            .await?
            .ok_or_else(|| format!("Task '{identity}' not found"))?;

        if projection.status == TaskProjectionStatus::Cancelled {
            info!(%identity, "Task is already cancelled; idempotent no-op");
            return Ok(());
        }

        if projection.status.is_terminal() {
            return Err(format!(
                "Cannot cancel task in terminal status '{}'",
                projection.status
            ));
        }

        let transitioned = self
            .projections
            .transition_guarded(
                identity,
                &[TaskProjectionStatus::Queued, TaskProjectionStatus::Running],
                TaskProjectionStatus::Cancelled,
                Some("Cancellation requested"),
            )
            .await?;

        if !transitioned {
            warn!(%identity, "Guarded cancellation transition did not match active status");
        }

        let workflow_id = identity.workflow_id();
        if let Err(err) = self.canceller.cancel_workflow(&workflow_id).await {
            warn!(
                %identity,
                %workflow_id,
                %err,
                "Workflow engine cancellation returned an error (workflow may already be closed)"
            );
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    use crate::application::{
        durable_tasks::DurableTaskKind,
        ports::{
            task_projection::{MockTaskProjectionRepository, TaskProjectionRecord},
            workflow_execution::MockWorkflowCanceller,
        },
    };

    fn make_projection(
        identity: DurableTaskId,
        status: TaskProjectionStatus,
    ) -> TaskProjectionRecord {
        TaskProjectionRecord {
            kind: identity.kind,
            task_id: identity.task_id,
            workspace_id: identity.workspace_id,
            status,
            error_message: None,
            progress_bytes: None,
            result_value: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
        }
    }

    #[tokio::test]
    async fn cancel_active_task_transitions_and_cancels_workflow() {
        let ws_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let identity = DurableTaskId::new(DurableTaskKind::QueryExecution, ws_id, task_id);

        let mut projections = MockTaskProjectionRepository::new();
        let record = make_projection(identity, TaskProjectionStatus::Running);
        projections
            .expect_find_projection()
            .with(mockall::predicate::eq(identity))
            .returning(move |_| {
                let rec = record.clone();
                Box::pin(async move { Ok(Some(rec)) })
            });
        projections
            .expect_transition_guarded()
            .withf(move |id, expected, new_status, _| {
                *id == identity
                    && expected.contains(&TaskProjectionStatus::Running)
                    && *new_status == TaskProjectionStatus::Cancelled
            })
            .returning(|_, _, _, _| Box::pin(async { Ok(true) }));

        let mut canceller = MockWorkflowCanceller::new();
        canceller
            .expect_cancel_workflow()
            .with(mockall::predicate::eq(identity.workflow_id()))
            .returning(|_| Box::pin(async { Ok(()) }));

        let service =
            DurableTaskCancellationService::new(Arc::new(projections), Arc::new(canceller));
        let res = service.cancel_task(identity).await;
        assert!(res.is_ok());
    }

    #[tokio::test]
    async fn cancel_already_cancelled_task_is_idempotent_ok() {
        let ws_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let identity = DurableTaskId::new(DurableTaskKind::LakeIngestion, ws_id, task_id);

        let mut projections = MockTaskProjectionRepository::new();
        let record = make_projection(identity, TaskProjectionStatus::Cancelled);
        projections
            .expect_find_projection()
            .returning(move |_| {
                let rec = record.clone();
                Box::pin(async move { Ok(Some(rec)) })
            });

        let canceller = MockWorkflowCanceller::new();
        let service =
            DurableTaskCancellationService::new(Arc::new(projections), Arc::new(canceller));
        let res = service.cancel_task(identity).await;
        assert!(res.is_ok());
    }

    #[tokio::test]
    async fn cancel_completed_task_returns_error() {
        let ws_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let identity = DurableTaskId::new(DurableTaskKind::DbtMaterialization, ws_id, task_id);

        let mut projections = MockTaskProjectionRepository::new();
        let record = make_projection(identity, TaskProjectionStatus::Completed);
        projections
            .expect_find_projection()
            .returning(move |_| {
                let rec = record.clone();
                Box::pin(async move { Ok(Some(rec)) })
            });

        let canceller = MockWorkflowCanceller::new();
        let service =
            DurableTaskCancellationService::new(Arc::new(projections), Arc::new(canceller));
        let res = service.cancel_task(identity).await;
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("Cannot cancel task in terminal status"));
    }

    #[tokio::test]
    async fn cancel_missing_task_returns_not_found() {
        let ws_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let identity = DurableTaskId::new(DurableTaskKind::DatasetReconciliation, ws_id, task_id);

        let mut projections = MockTaskProjectionRepository::new();
        projections
            .expect_find_projection()
            .returning(|_| Box::pin(async { Ok(None) }));

        let canceller = MockWorkflowCanceller::new();
        let service =
            DurableTaskCancellationService::new(Arc::new(projections), Arc::new(canceller));
        let res = service.cancel_task(identity).await;
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("not found"));
    }
}
