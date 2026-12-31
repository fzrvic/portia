use std::sync::Arc;
use chrono::{Duration, Utc};
use tracing::{error, info, warn};

use crate::temporal::routing::WorkflowRoute;
use crate::temporal::task_dispatch::{
    WorkflowDispatchEnvelope, WorkflowDispatchOutboxRepository, WorkflowLaunchError,
    WorkflowLauncher,
};

pub const MAX_DISPATCH_ATTEMPTS: i32 = 10;

#[derive(Clone)]
pub struct DurableTaskDispatchService {
    outbox: Arc<dyn WorkflowDispatchOutboxRepository>,
    launcher: Arc<dyn WorkflowLauncher>,
    route: WorkflowRoute,
}

impl DurableTaskDispatchService {
    pub fn new(
        outbox: Arc<dyn WorkflowDispatchOutboxRepository>,
        launcher: Arc<dyn WorkflowLauncher>,
    ) -> Self {
        Self::for_route(outbox, launcher, WorkflowRoute::rust())
    }

    pub fn for_route(
        outbox: Arc<dyn WorkflowDispatchOutboxRepository>,
        launcher: Arc<dyn WorkflowLauncher>,
        route: WorkflowRoute,
    ) -> Self {
        Self {
            outbox,
            launcher,
            route,
        }
    }

    pub async fn dispatch_batch(
        &self,
        limit: i64,
        lease_duration_secs: i64,
    ) -> Result<usize, String> {
        let envelopes = self
            .outbox
            .lease_batch(
                self.route.orchestrator,
                &self.route.task_queue,
                limit,
                lease_duration_secs,
            )
            .await?;
        if envelopes.is_empty() {
            return Ok(0);
        }

        let mut dispatched_count = 0;

        for envelope in envelopes {
            match self.dispatch_single(&envelope).await {
                Ok(launched) => {
                    if launched {
                        dispatched_count += 1;
                    }
                }
                Err(err) => {
                    warn!(
                        id = %envelope.id,
                        task_id = %envelope.task_id,
                        task_kind = %envelope.task_kind,
                        orchestrator = %envelope.orchestrator,
                        task_queue = %envelope.task_queue,
                        attempt = envelope.attempt,
                        error = %err,
                        "Failed to dispatch workflow from outbox"
                    );
                }
            }
        }

        Ok(dispatched_count)
    }

    async fn dispatch_single(&self, envelope: &WorkflowDispatchEnvelope) -> Result<bool, String> {
        if envelope.orchestrator != self.route.orchestrator
            || envelope.task_queue != self.route.task_queue
        {
            return Err(format!(
                "Refusing outbox row routed to {}:{} on dispatcher for {}:{}",
                envelope.orchestrator,
                envelope.task_queue,
                self.route.orchestrator,
                self.route.task_queue
            ));
        }

        match self.launcher.launch_workflow(envelope).await {
            Ok(run_id) => {
                info!(
                    id = %envelope.id,
                    task_id = %envelope.task_id,
                    task_kind = %envelope.task_kind,
                    orchestrator = %envelope.orchestrator,
                    task_queue = %envelope.task_queue,
                    run_id = %run_id,
                    "Successfully launched workflow from outbox"
                );
                self.outbox.acknowledge(envelope.id, envelope.attempt).await?;
                Ok(true)
            }
            Err(WorkflowLaunchError::AlreadyStarted(msg)) => {
                info!(
                    id = %envelope.id,
                    task_id = %envelope.task_id,
                    task_kind = %envelope.task_kind,
                    orchestrator = %envelope.orchestrator,
                    task_queue = %envelope.task_queue,
                    msg = %msg,
                    "Workflow already started in execution engine; acknowledging outbox row"
                );
                self.outbox.acknowledge(envelope.id, envelope.attempt).await?;
                Ok(true)
            }
            Err(WorkflowLaunchError::Failed(err)) => {
                if envelope.attempt >= MAX_DISPATCH_ATTEMPTS {
                    error!(
                        id = %envelope.id,
                        task_id = %envelope.task_id,
                        task_kind = %envelope.task_kind,
                        orchestrator = %envelope.orchestrator,
                        task_queue = %envelope.task_queue,
                        attempts = envelope.attempt,
                        error = %err,
                        "Workflow dispatch exceeded max attempts; marking outbox item as failed"
                    );
                    self.outbox.fail(envelope.id, envelope.attempt, &err).await?;
                } else {
                    let backoff_secs = 2_i64.pow(envelope.attempt.min(6) as u32) * 5;
                    let next_attempt = Utc::now() + Duration::seconds(backoff_secs);
                    self.outbox
                        .record_retry(envelope.id, envelope.attempt, &err, next_attempt)
                        .await?;
                }
                Ok(false)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    use crate::temporal::{
        routing::{DispatchOrchestrator, RUST_TASK_QUEUE},
        status::DispatchStatus,
        task_dispatch::{MockWorkflowDispatchOutboxRepository, MockWorkflowLauncher},
        task_identity::DurableTaskKind,
    };

    fn make_envelope(attempt: i32) -> WorkflowDispatchEnvelope {
        make_envelope_for_route(attempt, WorkflowRoute::rust())
    }

    fn make_envelope_for_route(attempt: i32, route: WorkflowRoute) -> WorkflowDispatchEnvelope {
        WorkflowDispatchEnvelope {
            id: Uuid::new_v4(),
            task_kind: DurableTaskKind::QueryExecution,
            task_id: Uuid::new_v4(),
            workspace_id: Uuid::new_v4(),
            workflow_id: "query-execution-123".into(),
            schema_version: 1,
            orchestrator: route.orchestrator,
            task_queue: route.task_queue,
            command_payload: serde_json::json!({"sql": "select 1"}),
            status: DispatchStatus::Leased,
            attempt,
            next_attempt_at: Utc::now(),
            leased_until: Some(Utc::now() + Duration::seconds(60)),
            error_message: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn successful_launch_acknowledges_outbox_item() {
        let envelope = make_envelope(1);
        let id = envelope.id;
        let env_clone = envelope.clone();

        let mut outbox = MockWorkflowDispatchOutboxRepository::new();
        outbox
            .expect_lease_batch()
            .withf(|orch, queue, _, _| {
                *orch == DispatchOrchestrator::Rust && queue == RUST_TASK_QUEUE
            })
            .returning(move |_, _, _, _| {
                let envs = vec![env_clone.clone()];
                Box::pin(async move { Ok(envs) })
            });
        outbox
            .expect_acknowledge()
            .with(mockall::predicate::eq(id), mockall::predicate::eq(1))
            .returning(|_, _| Box::pin(async { Ok(()) }));

        let mut launcher = MockWorkflowLauncher::new();
        launcher
            .expect_launch_workflow()
            .returning(|_| Box::pin(async { Ok("run-123".into()) }));

        let service = DurableTaskDispatchService::new(Arc::new(outbox), Arc::new(launcher));
        let count = service.dispatch_batch(10, 60).await.unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn already_started_acknowledges_outbox_item() {
        let envelope = make_envelope(1);
        let id = envelope.id;
        let env_clone = envelope.clone();

        let mut outbox = MockWorkflowDispatchOutboxRepository::new();
        outbox
            .expect_lease_batch()
            .returning(move |_, _, _, _| {
                let envs = vec![env_clone.clone()];
                Box::pin(async move { Ok(envs) })
            });
        outbox
            .expect_acknowledge()
            .with(mockall::predicate::eq(id), mockall::predicate::eq(1))
            .returning(|_, _| Box::pin(async { Ok(()) }));

        let mut launcher = MockWorkflowLauncher::new();
        launcher.expect_launch_workflow().returning(|_| {
            Box::pin(async { Err(WorkflowLaunchError::AlreadyStarted("already running".into())) })
        });

        let service = DurableTaskDispatchService::new(Arc::new(outbox), Arc::new(launcher));
        let count = service.dispatch_batch(10, 60).await.unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn transient_failure_records_retry() {
        let envelope = make_envelope(2);
        let id = envelope.id;
        let env_clone = envelope.clone();

        let mut outbox = MockWorkflowDispatchOutboxRepository::new();
        outbox
            .expect_lease_batch()
            .returning(move |_, _, _, _| {
                let envs = vec![env_clone.clone()];
                Box::pin(async move { Ok(envs) })
            });
        outbox
            .expect_record_retry()
            .withf(move |env_id, attempt, err, _| *env_id == id && *attempt == 2 && err == "network error")
            .returning(|_, _, _, _| Box::pin(async { Ok(()) }));

        let mut launcher = MockWorkflowLauncher::new();
        launcher.expect_launch_workflow().returning(|_| {
            Box::pin(async { Err(WorkflowLaunchError::Failed("network error".into())) })
        });

        let service = DurableTaskDispatchService::new(Arc::new(outbox), Arc::new(launcher));
        let count = service.dispatch_batch(10, 60).await.unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn max_attempts_exceeded_marks_as_failed() {
        let envelope = make_envelope(MAX_DISPATCH_ATTEMPTS);
        let id = envelope.id;
        let env_clone = envelope.clone();

        let mut outbox = MockWorkflowDispatchOutboxRepository::new();
        outbox
            .expect_lease_batch()
            .returning(move |_, _, _, _| {
                let envs = vec![env_clone.clone()];
                Box::pin(async move { Ok(envs) })
            });
        outbox
            .expect_fail()
            .withf(move |env_id, attempt, err| *env_id == id && *attempt == MAX_DISPATCH_ATTEMPTS && err == "fatal error")
            .returning(|_, _, _| Box::pin(async { Ok(()) }));

        let mut launcher = MockWorkflowLauncher::new();
        launcher.expect_launch_workflow().returning(|_| {
            Box::pin(async { Err(WorkflowLaunchError::Failed("fatal error".into())) })
        });

        let service = DurableTaskDispatchService::new(Arc::new(outbox), Arc::new(launcher));
        let count = service.dispatch_batch(10, 60).await.unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn refuses_python_routed_envelope_on_rust_dispatcher() {
        let py_envelope = make_envelope_for_route(1, WorkflowRoute::python_default());
        let env_clone = py_envelope.clone();

        let mut outbox = MockWorkflowDispatchOutboxRepository::new();
        outbox
            .expect_lease_batch()
            .returning(move |_, _, _, _| {
                let envs = vec![env_clone.clone()];
                Box::pin(async move { Ok(envs) })
            });
        // Must not acknowledge, retry, or fail a mismatched envelope.

        let launcher = MockWorkflowLauncher::new();
        let service = DurableTaskDispatchService::for_route(
            Arc::new(outbox),
            Arc::new(launcher),
            WorkflowRoute::rust(),
        );
        let count = service.dispatch_batch(10, 60).await.unwrap();
        assert_eq!(count, 0);
    }
}
