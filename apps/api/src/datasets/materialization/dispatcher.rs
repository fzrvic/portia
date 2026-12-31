use std::sync::Arc;

use tracing::info;
use uuid::Uuid;

use crate::{
    datasets::materialization::scope::{LakeChange, LakeRefreshScope},
    datasets::materialization::WorkspaceLakeRefreshRepository,
    lake::repository::change_outbox::LakeChangeOutboxRepository,
};

/// Materializes datasets into query environments in response to Lake change events.
/// Keeping this boundary explicit lets storage changes be committed independently of Temporal.
pub struct LakeChangeDispatcher {
    outbox: Arc<dyn LakeChangeOutboxRepository>,
    refresh_jobs: Arc<dyn WorkspaceLakeRefreshRepository>,
}

impl LakeChangeDispatcher {
    pub fn new(
        outbox: Arc<dyn LakeChangeOutboxRepository>,
        refresh_jobs: Arc<dyn WorkspaceLakeRefreshRepository>,
    ) -> Self {
        Self {
            outbox,
            refresh_jobs,
        }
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
            let scope = LakeRefreshScope::from_changes(events.iter().map(|event| LakeChange {
                lake_table_id: event.lake_table_id,
                change_type: event.change_type.clone(),
            }));
            let job_id = Uuid::new_v4();
            let workflow_id = format!("workspace-lake-refresh-{job_id}");
            let job = match self
                .refresh_jobs
                .create_or_find_active(workspace_id, job_id, &workflow_id, &event_ids, &scope)
                .await
            {
                Ok(job) => job,
                Err(error) => {
                    let _ = self.outbox.release(&event_ids).await;
                    return Err(error);
                }
            };
            if job.id != job_id {
                self.outbox
                    .release(&event_ids)
                    .await
                    .map_err(|error| error.to_string())?;
                continue;
            }
            info!(%workspace_id, %job_id, "enqueued workspace lake refresh workflow");
            dispatched += 1;
        }
        Ok(dispatched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use crate::datasets::materialization::{EnvironmentLakeRefreshState, WorkspaceLakeRefreshJob};
    use crate::lake::repository::change_outbox::LakeChangeOutboxEvent;
    use crate::lake::LakeChangeEvent;

    struct EmptyOutbox;

    #[async_trait::async_trait]
    impl LakeChangeOutboxRepository for EmptyOutbox {
        async fn record_event(&self, _: &LakeChangeEvent) -> Result<(), String> {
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
            _: &[Uuid],
            _: &LakeRefreshScope,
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
        ) -> Result<Vec<EnvironmentLakeRefreshState>, String> {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn empty_outbox_does_not_start_a_refresh() {
        let dispatcher =
            LakeChangeDispatcher::new(Arc::new(EmptyOutbox), Arc::new(UnusedRefreshJobs));

        assert_eq!(dispatcher.dispatch_pending().await.unwrap(), 0);
    }

    struct PendingWorkspaceOutbox {
        workspace_id: Uuid,
        events: Vec<LakeChangeOutboxEvent>,
        claims: AtomicUsize,
        released: Mutex<Vec<Uuid>>,
    }

    #[async_trait::async_trait]
    impl LakeChangeOutboxRepository for PendingWorkspaceOutbox {
        async fn record_event(&self, _: &LakeChangeEvent) -> Result<(), String> {
            Ok(())
        }

        async fn pending_workspaces(&self, _: i64) -> Result<Vec<Uuid>, String> {
            Ok(vec![self.workspace_id])
        }

        async fn claim_workspace(&self, _: Uuid) -> Result<Vec<LakeChangeOutboxEvent>, String> {
            self.claims.fetch_add(1, Ordering::SeqCst);
            Ok(self.events.clone())
        }

        async fn release(&self, event_ids: &[Uuid]) -> Result<(), String> {
            self.released.lock().unwrap().extend_from_slice(event_ids);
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
            _: &[Uuid],
            _: &LakeRefreshScope,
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
        ) -> Result<Vec<EnvironmentLakeRefreshState>, String> {
            Ok(Vec::new())
        }
    }

    struct RecordingRefreshJobs {
        captured: Mutex<Vec<(Uuid, Vec<Uuid>, LakeRefreshScope)>>,
        fail: bool,
    }

    #[async_trait::async_trait]
    impl WorkspaceLakeRefreshRepository for RecordingRefreshJobs {
        async fn active_for_workspace(
            &self,
            _: Uuid,
        ) -> Result<Option<WorkspaceLakeRefreshJob>, String> {
            Ok(None)
        }

        async fn create_or_find_active(
            &self,
            workspace_id: Uuid,
            job_id: Uuid,
            workflow_id: &str,
            event_ids: &[Uuid],
            scope: &LakeRefreshScope,
        ) -> Result<WorkspaceLakeRefreshJob, String> {
            self.captured
                .lock()
                .unwrap()
                .push((job_id, event_ids.to_vec(), scope.clone()));
            if self.fail {
                return Err("forced outbox failure".to_string());
            }
            Ok(WorkspaceLakeRefreshJob {
                id: job_id,
                workspace_id,
                workflow_id: workflow_id.to_string(),
                status: "QUEUED".to_string(),
                error_message: None,
                created_at: chrono::Utc::now(),
                started_at: None,
                completed_at: None,
            })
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
        ) -> Result<Vec<EnvironmentLakeRefreshState>, String> {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn active_refresh_leaves_events_unclaimed_for_the_next_pass() {
        let outbox = Arc::new(PendingWorkspaceOutbox {
            workspace_id: Uuid::new_v4(),
            events: Vec::new(),
            claims: AtomicUsize::new(0),
            released: Mutex::new(Vec::new()),
        });
        let dispatcher = LakeChangeDispatcher::new(outbox.clone(), Arc::new(ActiveRefreshJobs));

        assert_eq!(dispatcher.dispatch_pending().await.unwrap(), 0);
        assert_eq!(outbox.claims.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn passes_computed_scope_and_releases_events_on_accept_failure() {
        let workspace_id = Uuid::new_v4();
        let table_id = Uuid::new_v4();
        let event_id = Uuid::new_v4();
        let event = LakeChangeOutboxEvent {
            id: event_id,
            workspace_id,
            lake_table_id: Some(table_id),
            change_type: "CREATED".to_string(),
            producer_type: "QUERY".to_string(),
            producer_id: None,
            producer_revision_id: None,
            materialization_run_id: None,
            lake_revision: 1,
            created_at: chrono::Utc::now(),
            dispatched_at: None,
        };

        let outbox = Arc::new(PendingWorkspaceOutbox {
            workspace_id,
            events: vec![event.clone()],
            claims: AtomicUsize::new(0),
            released: Mutex::new(Vec::new()),
        });
        let jobs = Arc::new(RecordingRefreshJobs {
            captured: Mutex::new(Vec::new()),
            fail: false,
        });
        let dispatcher = LakeChangeDispatcher::new(outbox.clone(), jobs.clone());
        assert_eq!(dispatcher.dispatch_pending().await.unwrap(), 1);
        let captured = jobs.captured.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert_eq!(captured[0].1, vec![event_id]);
        assert_eq!(captured[0].2, LakeRefreshScope::Tables(vec![table_id]));

        let fail_outbox = Arc::new(PendingWorkspaceOutbox {
            workspace_id,
            events: vec![event],
            claims: AtomicUsize::new(0),
            released: Mutex::new(Vec::new()),
        });
        let fail_jobs = Arc::new(RecordingRefreshJobs {
            captured: Mutex::new(Vec::new()),
            fail: true,
        });
        let fail_dispatcher = LakeChangeDispatcher::new(fail_outbox.clone(), fail_jobs);
        assert!(fail_dispatcher.dispatch_pending().await.is_err());
        assert_eq!(*fail_outbox.released.lock().unwrap(), vec![event_id]);
    }
}
