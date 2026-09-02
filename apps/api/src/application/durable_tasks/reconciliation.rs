use std::sync::Arc;
use tracing::{info, warn};

use crate::application::{
    durable_tasks::DurableTaskId,
    ports::{
        task_projection::{TaskProjectionRepository, TaskProjectionStatus},
        workflow_execution::{WorkflowExecutionStatus, WorkflowStatusDescriber},
    },
};

#[derive(Clone)]
pub struct DurableTaskReconciliationService {
    projections: Arc<dyn TaskProjectionRepository>,
    describer: Arc<dyn WorkflowStatusDescriber>,
}

impl DurableTaskReconciliationService {
    pub fn new(
        projections: Arc<dyn TaskProjectionRepository>,
        describer: Arc<dyn WorkflowStatusDescriber>,
    ) -> Self {
        Self {
            projections,
            describer,
        }
    }

    pub async fn reconcile_task(
        &self,
        identity: DurableTaskId,
    ) -> Result<Option<TaskProjectionStatus>, String> {
        let projection = match self.projections.find_projection(identity).await? {
            Some(proj) => proj,
            None => return Ok(None),
        };

        if projection.status.is_terminal() {
            return Ok(Some(projection.status));
        }

        let workflow_id = identity.workflow_id();
        let desc = match self.describer.describe_workflow(&workflow_id).await {
            Ok(desc) => desc,
            Err(err) => {
                warn!(%identity, %workflow_id, %err, "Failed to describe workflow status during reconciliation");
                return Ok(Some(projection.status));
            }
        };

        match desc.status {
            WorkflowExecutionStatus::Completed => {
                info!(%identity, "Reconciling projection to COMPLETED based on engine status");
                self.projections
                    .transition_guarded(
                        identity,
                        &[TaskProjectionStatus::Queued, TaskProjectionStatus::Running],
                        TaskProjectionStatus::Completed,
                        None,
                    )
                    .await?;
                Ok(Some(TaskProjectionStatus::Completed))
            }
            WorkflowExecutionStatus::Failed
            | WorkflowExecutionStatus::Terminated
            | WorkflowExecutionStatus::TimedOut => {
                let err_msg = desc
                    .error_message
                    .unwrap_or_else(|| "Workflow terminated in execution engine".to_string());
                info!(%identity, error = %err_msg, "Reconciling projection to FAILED based on engine status");
                self.projections
                    .transition_guarded(
                        identity,
                        &[TaskProjectionStatus::Queued, TaskProjectionStatus::Running],
                        TaskProjectionStatus::Failed,
                        Some(&err_msg),
                    )
                    .await?;
                Ok(Some(TaskProjectionStatus::Failed))
            }
            WorkflowExecutionStatus::Cancelled => {
                info!(%identity, "Reconciling projection to CANCELLED based on engine status");
                self.projections
                    .transition_guarded(
                        identity,
                        &[TaskProjectionStatus::Queued, TaskProjectionStatus::Running],
                        TaskProjectionStatus::Cancelled,
                        Some("Workflow cancelled in execution engine"),
                    )
                    .await?;
                Ok(Some(TaskProjectionStatus::Cancelled))
            }
            WorkflowExecutionStatus::Running => Ok(Some(TaskProjectionStatus::Running)),
            WorkflowExecutionStatus::NotFound => {
                // If workflow is not found and projection is still QUEUED/RUNNING, it may not have been dispatched yet
                Ok(Some(projection.status))
            }
        }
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
            workflow_execution::{MockWorkflowStatusDescriber, WorkflowExecutionDesc},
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
    async fn terminal_projection_returns_existing_without_describing_engine() {
        let ws_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let identity = DurableTaskId::new(DurableTaskKind::QueryExecution, ws_id, task_id);

        let mut projections = MockTaskProjectionRepository::new();
        let record = make_projection(identity, TaskProjectionStatus::Completed);
        projections
            .expect_find_projection()
            .returning(move |_| {
                let rec = record.clone();
                Box::pin(async move { Ok(Some(rec)) })
            });

        let describer = MockWorkflowStatusDescriber::new();
        let service =
            DurableTaskReconciliationService::new(Arc::new(projections), Arc::new(describer));

        let status = service.reconcile_task(identity).await.unwrap();
        assert_eq!(status, Some(TaskProjectionStatus::Completed));
    }

    #[tokio::test]
    async fn running_projection_reconciles_to_completed() {
        let ws_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let identity = DurableTaskId::new(DurableTaskKind::LakeIngestion, ws_id, task_id);

        let mut projections = MockTaskProjectionRepository::new();
        let record = make_projection(identity, TaskProjectionStatus::Running);
        projections
            .expect_find_projection()
            .returning(move |_| {
                let rec = record.clone();
                Box::pin(async move { Ok(Some(rec)) })
            });
        projections
            .expect_transition_guarded()
            .withf(move |id, _, status, _| *id == identity && *status == TaskProjectionStatus::Completed)
            .returning(|_, _, _, _| Box::pin(async { Ok(true) }));

        let mut describer = MockWorkflowStatusDescriber::new();
        describer
            .expect_describe_workflow()
            .with(mockall::predicate::eq(identity.workflow_id()))
            .returning(|wf_id| {
                let wf_id = wf_id.to_string();
                Box::pin(async move {
                    Ok(WorkflowExecutionDesc {
                        workflow_id: wf_id,
                        status: WorkflowExecutionStatus::Completed,
                        error_message: None,
                    })
                })
            });

        let service =
            DurableTaskReconciliationService::new(Arc::new(projections), Arc::new(describer));

        let status = service.reconcile_task(identity).await.unwrap();
        assert_eq!(status, Some(TaskProjectionStatus::Completed));
    }

    #[tokio::test]
    async fn running_projection_reconciles_to_failed() {
        let ws_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let identity = DurableTaskId::new(DurableTaskKind::DbtMaterialization, ws_id, task_id);

        let mut projections = MockTaskProjectionRepository::new();
        let record = make_projection(identity, TaskProjectionStatus::Running);
        projections
            .expect_find_projection()
            .returning(move |_| {
                let rec = record.clone();
                Box::pin(async move { Ok(Some(rec)) })
            });
        projections
            .expect_transition_guarded()
            .withf(move |id, _, status, err| {
                *id == identity
                    && *status == TaskProjectionStatus::Failed
                    && *err == Some("workflow timed out")
            })
            .returning(|_, _, _, _| Box::pin(async { Ok(true) }));

        let mut describer = MockWorkflowStatusDescriber::new();
        describer
            .expect_describe_workflow()
            .returning(|wf_id| {
                let wf_id = wf_id.to_string();
                Box::pin(async move {
                    Ok(WorkflowExecutionDesc {
                        workflow_id: wf_id,
                        status: WorkflowExecutionStatus::TimedOut,
                        error_message: Some("workflow timed out".into()),
                    })
                })
            });

        let service =
            DurableTaskReconciliationService::new(Arc::new(projections), Arc::new(describer));

        let status = service.reconcile_task(identity).await.unwrap();
        assert_eq!(status, Some(TaskProjectionStatus::Failed));
    }
}
