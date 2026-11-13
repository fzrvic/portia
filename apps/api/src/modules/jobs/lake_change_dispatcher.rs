use std::sync::Arc;

use tracing::{info, warn};
use uuid::Uuid;

use crate::{
    application::ports::{
        lake_change_outbox::LakeChangeOutboxRepository,
        task_dispatch::WorkflowDispatchOutboxRepository,
        workspace_lake_refresh::{WorkspaceLakeRefreshRepository, WorkspaceLakeRefreshStarter},
    },
    domain::lake_refresh_scope::{LakeChange, LakeRefreshScope},
    workflows::workspace_lake_refresh::WorkspaceLakeRefreshInput,
};

/// Coordinates the lake bounded context's transactional outbox with the dataset-refresh workflow.
/// Keeping this boundary explicit lets storage changes be committed independently of Temporal.
pub struct LakeChangeDispatcher {
    outbox: Arc<dyn LakeChangeOutboxRepository>,
    refresh_jobs: Arc<dyn WorkspaceLakeRefreshRepository>,
    temporal: Arc<dyn WorkspaceLakeRefreshStarter>,
    workflow_outbox: Option<Arc<dyn WorkflowDispatchOutboxRepository>>,
}

impl LakeChangeDispatcher {
    pub fn new(
        outbox: Arc<dyn LakeChangeOutboxRepository>,
        refresh_jobs: Arc<dyn WorkspaceLakeRefreshRepository>,
        temporal: Arc<dyn WorkspaceLakeRefreshStarter>,
    ) -> Self {
        Self {
            outbox,
            refresh_jobs,
            temporal,
            workflow_outbox: None,
        }
    }

    pub fn with_workflow_outbox(
        mut self,
        workflow_outbox: Arc<dyn WorkflowDispatchOutboxRepository>,
    ) -> Self {
        self.workflow_outbox = Some(workflow_outbox);
        self
    }

    pub async fn dispatch_pending(&self) -> Result<usize, String> {
        let workspaces = self
            .outbox
            .pending_workspaces(100)
            .await
            .map_err(|error| error.to_string())?;
        let mut dispatched = 0;
        for workspace_id in workspaces {
            if self
                .refresh_jobs
                .active_for_workspace(workspace_id)
                .await
                .map_err(|error| error.to_string())?
                .is_some()
            {
                continue;
            }
            let events = self
                .outbox
                .claim_workspace(workspace_id)
                .await
                .map_err(|error| error.to_string())?;
            if events.is_empty() {
                continue;
            }
            let event_ids: Vec<Uuid> = events.iter().map(|event| event.id).collect();
            let job_id = Uuid::new_v4();
            let workflow_id = format!("workspace-lake-refresh-{job_id}");
            let job = self
                .refresh_jobs
                .create_or_find_active(workspace_id, job_id, &workflow_id)
                .await
                .map_err(|error| error.to_string())?;
            if job.id != job_id {
                self.outbox
                    .release(&event_ids)
                    .await
                    .map_err(|error| error.to_string())?;
                continue;
            }
            if let Some(workflow_outbox) = &self.workflow_outbox {
                let command = crate::domain::tasks::WorkspaceLakeRefreshCommand::new(
                    job_id,
                    workspace_id,
                    Vec::<Uuid>::new(),
                    crate::domain::lake_refresh_scope::LakeRefreshScope::FullWorkspace,
                )?;
                let dispatch_envelope =
                    crate::application::ports::task_dispatch::WorkflowDispatchEnvelope::from_command(
                        crate::application::durable_tasks::DurableTaskKind::WorkspaceLakeRefresh,
                        job_id,
                        workspace_id,
                        workflow_id.clone(),
                        &command,
                    )?;
                let _ = workflow_outbox.enqueue(&dispatch_envelope).await;
            }
            if let Err(error) = self
                .temporal
                .start_workspace_lake_refresh(WorkspaceLakeRefreshInput {
                    job_id,
                    workspace_id,
                    event_ids: event_ids.clone(),
                    scope: LakeRefreshScope::from_changes(events.iter().map(|event| LakeChange {
                        lake_table_id: event.lake_table_id,
                        change_type: event.change_type.clone(),
                    })),
                })
                .await
            {
                warn!(%workspace_id, %job_id, %error, "could not start workspace lake refresh workflow");
                self.refresh_jobs
                    .fail(job_id, &error)
                    .await
                    .map_err(|database_error| database_error.to_string())?;
                self.outbox
                    .release(&event_ids)
                    .await
                    .map_err(|database_error| database_error.to_string())?;
                continue;
            }
            info!(%workspace_id, %job_id, "dispatched workspace lake refresh workflow");
            dispatched += 1;
        }
        Ok(dispatched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::application::ports::{
        lake_change_outbox::LakeChangeOutboxEvent, workspace_lake_refresh::WorkspaceLakeRefreshJob,
    };

    struct EmptyOutbox;

    #[async_trait::async_trait]
    impl LakeChangeOutboxRepository for EmptyOutbox {
        async fn record_event(&self, _: &crate::domain::lake::LakeChangeEvent) -> Result<(), String> {
            Ok(())
        }

        async fn pending_workspaces(&self, _: i64) -> Result<Vec<Uuid>, String> {
            Ok(Vec::new())
        }

        async fn claim_workspace(&self, _: Uuid) -> Result<Vec<LakeChangeOutboxEvent>, String> {
            panic!("an empty outbox must not be claimed")
        }

        async fn release(&self, _: &[Uuid]) -> Result<(), String> {
            Ok(())
        }

        async fn acknowledge(&self, _: &[Uuid]) -> Result<(), String> {
            Ok(())
        }

        async fn max_revision(&self, _: &[Uuid]) -> Result<i64, String> {
            Ok(0)
        }
    }

    struct UnusedRefreshJobs;

    #[async_trait::async_trait]
    impl WorkspaceLakeRefreshRepository for UnusedRefreshJobs {
        async fn active_for_workspace(
            &self,
            _: Uuid,
        ) -> Result<Option<WorkspaceLakeRefreshJob>, String> {
            panic!("no workspace should be inspected")
        }

        async fn create_or_find_active(
            &self,
            _: Uuid,
            _: Uuid,
            _: &str,
        ) -> Result<WorkspaceLakeRefreshJob, String> {
            panic!("no refresh job should be created")
        }

        async fn start(&self, _: Uuid) -> Result<Option<WorkspaceLakeRefreshJob>, String> {
            Ok(None)
        }

        async fn complete(&self, _: Uuid) -> Result<(), String> {
            Ok(())
        }

        async fn fail(&self, _: Uuid, _: &str) -> Result<(), String> {
            Ok(())
        }

        async fn record_applied_revision(&self, _: Uuid, _: &[Uuid], _: i64) -> Result<(), String> {
            Ok(())
        }

        async fn list_applied_revisions(
            &self,
            _: Uuid,
        ) -> Result<
            Vec<crate::application::ports::workspace_lake_refresh::EnvironmentLakeRefreshState>,
            String,
        > {
            Ok(Vec::new())
        }
    }

    struct UnusedStarter;

    #[async_trait::async_trait]
    impl WorkspaceLakeRefreshStarter for UnusedStarter {
        async fn start_workspace_lake_refresh(
            &self,
            _: WorkspaceLakeRefreshInput,
        ) -> Result<String, String> {
            panic!("no workflow should be started")
        }
    }

    #[tokio::test]
    async fn empty_outbox_does_not_start_a_refresh() {
        let dispatcher = LakeChangeDispatcher::new(
            Arc::new(EmptyOutbox),
            Arc::new(UnusedRefreshJobs),
            Arc::new(UnusedStarter),
        );

        assert_eq!(dispatcher.dispatch_pending().await.unwrap(), 0);
    }

    struct PendingWorkspaceOutbox {
        workspace_id: Uuid,
        claims: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl LakeChangeOutboxRepository for PendingWorkspaceOutbox {
        async fn record_event(&self, _: &crate::domain::lake::LakeChangeEvent) -> Result<(), String> {
            Ok(())
        }

        async fn pending_workspaces(&self, _: i64) -> Result<Vec<Uuid>, String> {
            Ok(vec![self.workspace_id])
        }

        async fn claim_workspace(&self, _: Uuid) -> Result<Vec<LakeChangeOutboxEvent>, String> {
            self.claims.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        }

        async fn release(&self, _: &[Uuid]) -> Result<(), String> {
            Ok(())
        }

        async fn acknowledge(&self, _: &[Uuid]) -> Result<(), String> {
            Ok(())
        }

        async fn max_revision(&self, _: &[Uuid]) -> Result<i64, String> {
            Ok(0)
        }
    }

    struct ActiveRefreshJobs;

    #[async_trait::async_trait]
    impl WorkspaceLakeRefreshRepository for ActiveRefreshJobs {
        async fn active_for_workspace(
            &self,
            workspace_id: Uuid,
        ) -> Result<Option<WorkspaceLakeRefreshJob>, String> {
            Ok(Some(WorkspaceLakeRefreshJob {
                id: Uuid::new_v4(),
                workspace_id,
                workflow_id: "workspace-lake-refresh-active".to_string(),
                status: "RUNNING".to_string(),
                error_message: None,
                created_at: chrono::Utc::now(),
                started_at: Some(chrono::Utc::now()),
                completed_at: None,
            }))
        }

        async fn create_or_find_active(
            &self,
            _: Uuid,
            _: Uuid,
            _: &str,
        ) -> Result<WorkspaceLakeRefreshJob, String> {
            panic!("an active refresh must not create another job")
        }

        async fn start(&self, _: Uuid) -> Result<Option<WorkspaceLakeRefreshJob>, String> {
            Ok(None)
        }

        async fn complete(&self, _: Uuid) -> Result<(), String> {
            Ok(())
        }

        async fn fail(&self, _: Uuid, _: &str) -> Result<(), String> {
            Ok(())
        }

        async fn record_applied_revision(&self, _: Uuid, _: &[Uuid], _: i64) -> Result<(), String> {
            Ok(())
        }

        async fn list_applied_revisions(
            &self,
            _: Uuid,
        ) -> Result<
            Vec<crate::application::ports::workspace_lake_refresh::EnvironmentLakeRefreshState>,
            String,
        > {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn active_refresh_leaves_events_unclaimed_for_the_next_pass() {
        let outbox = Arc::new(PendingWorkspaceOutbox {
            workspace_id: Uuid::new_v4(),
            claims: AtomicUsize::new(0),
        });
        let dispatcher = LakeChangeDispatcher::new(
            outbox.clone(),
            Arc::new(ActiveRefreshJobs),
            Arc::new(UnusedStarter),
        );

        assert_eq!(dispatcher.dispatch_pending().await.unwrap(), 0);
        assert_eq!(outbox.claims.load(Ordering::SeqCst), 0);
    }
}
