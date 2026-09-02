use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

use crate::application::ports::{
    dataset::DatasetRepository,
    environment::EnvironmentRepository,
    lake::LakeRepository,
    lake_change_outbox::LakeChangeOutboxRepository,
    observability::TelemetryRecorder,
    task::TaskContext,
    workspace_lake_refresh::{
        EnvironmentSwapReceipt, LakeEnvironmentReconciler, WorkspaceLakeRefreshRepository,
        WorkspaceLockManager,
    },
};

pub use crate::application::ports::workspace_lake_refresh::WorkspaceLakeRefreshInput;
use crate::domain::{
    lake::{DatasetTableMembership, LakeTableName},
    lake_refresh_scope::LakeRefreshScope,
};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceLakeRefreshCommand {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub event_ids: Vec<Uuid>,
    pub scope: LakeRefreshScope,
}

impl WorkspaceLakeRefreshCommand {
    pub fn new(
        job_id: Uuid,
        workspace_id: Uuid,
        event_ids: Vec<Uuid>,
        scope: LakeRefreshScope,
    ) -> Result<Self, String> {
        if job_id.is_nil() {
            return Err("Job ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        Ok(Self {
            job_id,
            workspace_id,
            event_ids,
            scope,
        })
    }
}

impl From<WorkspaceLakeRefreshCommand> for WorkspaceLakeRefreshInput {
    fn from(cmd: WorkspaceLakeRefreshCommand) -> Self {
        Self {
            job_id: cmd.job_id,
            workspace_id: cmd.workspace_id,
            event_ids: cmd.event_ids,
            scope: cmd.scope,
        }
    }
}

impl From<WorkspaceLakeRefreshInput> for WorkspaceLakeRefreshCommand {
    fn from(input: WorkspaceLakeRefreshInput) -> Self {
        Self {
            job_id: input.job_id,
            workspace_id: input.workspace_id,
            event_ids: input.event_ids,
            scope: input.scope,
        }
    }
}

#[derive(Clone)]
pub struct WorkspaceLakeRefreshService {
    jobs: Arc<dyn WorkspaceLakeRefreshRepository>,
    datasets: Arc<dyn DatasetRepository>,
    lake: Arc<dyn LakeRepository>,
    environments: Arc<dyn EnvironmentRepository>,
    outbox: Arc<dyn LakeChangeOutboxRepository>,
    reconciler: Arc<dyn LakeEnvironmentReconciler>,
    locks: Arc<dyn WorkspaceLockManager>,
    telemetry: Arc<dyn TelemetryRecorder>,
}

impl WorkspaceLakeRefreshService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        jobs: Arc<dyn WorkspaceLakeRefreshRepository>,
        datasets: Arc<dyn DatasetRepository>,
        lake: Arc<dyn LakeRepository>,
        environments: Arc<dyn EnvironmentRepository>,
        outbox: Arc<dyn LakeChangeOutboxRepository>,
        reconciler: Arc<dyn LakeEnvironmentReconciler>,
        locks: Arc<dyn WorkspaceLockManager>,
        telemetry: Arc<dyn TelemetryRecorder>,
    ) -> Self {
        Self {
            jobs,
            datasets,
            lake,
            environments,
            outbox,
            reconciler,
            locks,
            telemetry,
        }
    }

    pub async fn refresh(
        &self,
        input: WorkspaceLakeRefreshInput,
        context: &dyn TaskContext,
    ) -> Result<(), String> {
        if self.jobs.start(input.job_id).await?.is_none() {
            return Ok(());
        }
        let started = Instant::now();
        let scope_label = match &input.scope {
            LakeRefreshScope::FullWorkspace => "full",
            _ => "targeted",
        };
        let result = self.refresh_started(&input, context).await;
        let status = if result.is_ok() {
            "completed"
        } else {
            "failed"
        };
        self.telemetry.record_refresh(scope_label, status);
        self.telemetry.record_refresh_duration(
            scope_label,
            status,
            started.elapsed().as_secs_f64(),
        );
        if let Err(error) = &result {
            let _ = self.jobs.fail(input.job_id, error).await;
        }
        result
    }

    async fn refresh_started(
        &self,
        input: &WorkspaceLakeRefreshInput,
        context: &dyn TaskContext,
    ) -> Result<(), String> {
        let lock = self
            .locks
            .acquire_workspace_lock(input.workspace_id)
            .await?;
        let mut receipts: Vec<EnvironmentSwapReceipt> = Vec::new();
        let result = async {
            if context.is_cancelled() {
                return Err("Workspace Lake refresh cancelled".to_string());
            }
            context.heartbeat();
            let datasets = self.datasets.list(input.workspace_id).await?;
            let tables = self.lake.list_lake_tables(input.workspace_id).await?;
            let table_names: HashMap<_, _> = tables
                .into_iter()
                .map(|table| LakeTableName::new(&table.name).map(|name| (table.id, name)))
                .collect::<Result<_, _>>()?;
            let targeted: Option<HashSet<_>> = match &input.scope {
                LakeRefreshScope::FullWorkspace => None,
                LakeRefreshScope::Tables(table_ids) => Some(table_ids.iter().copied().collect()),
            };
            let mut memberships = Vec::new();
            for dataset in datasets {
                if targeted
                    .as_ref()
                    .is_some_and(|ids| !dataset.table_ids.iter().any(|id| ids.contains(id)))
                {
                    continue;
                }
                for table_id in dataset.table_ids {
                    if let Some(table_name) = table_names.get(&table_id) {
                        memberships.push(DatasetTableMembership::new(
                            dataset.name.clone(),
                            table_name.clone(),
                        )?);
                    }
                }
            }
            let environments = self.environments.list(input.workspace_id).await?;
            let environment_ids = environments
                .iter()
                .map(|environment| environment.id)
                .collect::<Vec<_>>();
            let targeted_refresh = targeted.is_some();
            for environment in environments {
                if context.is_cancelled() {
                    return Err("Workspace Lake refresh cancelled".to_string());
                }
                context.heartbeat();
                if targeted_refresh && memberships.is_empty() {
                    continue;
                }
                receipts.push(
                    self.reconciler
                        .reconcile_and_swap_environment(
                            input.workspace_id,
                            environment.id,
                            environment.provider_type()?,
                            memberships.clone(),
                            targeted_refresh,
                            input.job_id,
                        )
                        .await?,
                );
            }
            let revision = self.outbox.max_revision(&input.event_ids).await?;
            self.jobs
                .record_applied_revision(input.job_id, &environment_ids, revision)
                .await?;
            self.outbox.acknowledge(&input.event_ids).await?;
            self.jobs.complete(input.job_id).await
        }
        .await;

        let release_result = lock.release().await;
        match result {
            Ok(()) => {
                let _ = self.reconciler.finalize_swaps(&receipts);
                release_result
            }
            Err(error) => {
                let rollback_error = self.reconciler.rollback_swaps(&receipts).err();
                let release_error = release_result.err();
                Err(match (rollback_error, release_error) {
                    (Some(rollback), _) => {
                        format!("{error}; environment rollback failed: {rollback}")
                    }
                    (None, Some(release)) => {
                        format!("{error}; workspace lock release failed: {release}")
                    }
                    _ => error,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    use crate::application::ports::{
        dataset::MockDatasetRepository,
        environment::MockEnvironmentRepository,
        lake::MockLakeRepository,
        lake_change_outbox::MockLakeChangeOutboxRepository,
        task::UncancellableTask,
        workspace_lake_refresh::{
            MockLakeEnvironmentReconciler, MockWorkspaceLakeRefreshRepository,
            MockWorkspaceLockManager,
        },
    };

    struct NoOpTelemetry;
    impl TelemetryRecorder for NoOpTelemetry {
        fn record_promotion(&self, _status: &str) {}
        fn record_refresh(&self, _scope: &str, _status: &str) {}
        fn record_refresh_duration(&self, _scope: &str, _status: &str, _duration_secs: f64) {}
    }

    #[tokio::test]
    async fn returns_ok_if_job_already_started_or_completed() {
        let mut jobs = MockWorkspaceLakeRefreshRepository::new();
        let job_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        jobs.expect_start()
            .with(mockall::predicate::eq(job_id))
            .returning(|_| Box::pin(async { Ok(None) }));

        let service = WorkspaceLakeRefreshService::new(
            Arc::new(jobs),
            Arc::new(MockDatasetRepository::new()),
            Arc::new(MockLakeRepository::new()),
            Arc::new(MockEnvironmentRepository::new()),
            Arc::new(MockLakeChangeOutboxRepository::new()),
            Arc::new(MockLakeEnvironmentReconciler::new()),
            Arc::new(MockWorkspaceLockManager::new()),
            Arc::new(NoOpTelemetry),
        );

        let input = WorkspaceLakeRefreshInput {
            job_id,
            workspace_id: ws_id,
            event_ids: vec![],
            scope: LakeRefreshScope::FullWorkspace,
        };

        let result = service.refresh(input, &UncancellableTask).await;
        assert!(result.is_ok());
    }

    #[test]
    fn workspace_lake_refresh_command_validates_inputs() {
        let job_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();

        let valid = WorkspaceLakeRefreshCommand::new(
            job_id,
            ws_id,
            vec![Uuid::new_v4()],
            LakeRefreshScope::FullWorkspace,
        );
        assert!(valid.is_ok());

        assert!(WorkspaceLakeRefreshCommand::new(
            Uuid::nil(),
            ws_id,
            vec![],
            LakeRefreshScope::FullWorkspace,
        ).is_err());
        assert!(WorkspaceLakeRefreshCommand::new(
            job_id,
            Uuid::nil(),
            vec![],
            LakeRefreshScope::FullWorkspace,
        ).is_err());
    }
}
