use std::sync::Arc;

use uuid::Uuid;

use super::repository::{DatasetJobRepository, DatasetRepository};
use crate::modules::{
    lake::repository::change_outbox::LakeChangeOutboxRepository,
    lake::{LakeChangeEvent, LakeChangeType, LakeProducerType, LakeRepository},
};
use crate::shared::temporal::TaskContext;
use crate::shared::workload::LimitedWorkloadService;

pub use crate::shared::temporal::commands::DatasetReconciliationCommand;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatasetReconciliationResult {
    pub job_id: Uuid,
}

#[derive(Clone)]
pub struct DatasetReconciliationService {
    jobs: Arc<dyn DatasetJobRepository>,
    datasets: Arc<dyn DatasetRepository>,
    lake: Arc<dyn LakeRepository>,
    workload: LimitedWorkloadService,
    outbox: Option<Arc<dyn LakeChangeOutboxRepository>>,
}

impl DatasetReconciliationService {
    pub fn new(
        jobs: Arc<dyn DatasetJobRepository>,
        datasets: Arc<dyn DatasetRepository>,
        lake: Arc<dyn LakeRepository>,
        workload: LimitedWorkloadService,
    ) -> Self {
        Self {
            jobs,
            datasets,
            lake,
            workload,
            outbox: None,
        }
    }

    pub fn with_outbox(
        jobs: Arc<dyn DatasetJobRepository>,
        datasets: Arc<dyn DatasetRepository>,
        lake: Arc<dyn LakeRepository>,
        workload: LimitedWorkloadService,
        outbox: Arc<dyn LakeChangeOutboxRepository>,
    ) -> Self {
        Self {
            jobs,
            datasets,
            lake,
            workload,
            outbox: Some(outbox),
        }
    }

    pub async fn run(
        &self,
        job_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<DatasetReconciliationResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_inner(job_id, context).await {
            Ok(output) => Ok(output),
            Err(error) => {
                let _ = self.jobs.fail_reconciliation_job(job_id, &error).await;
                Err(error)
            }
        }
    }

    pub async fn run_command(
        &self,
        command: DatasetReconciliationCommand,
        context: &dyn TaskContext,
    ) -> Result<DatasetReconciliationResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_command_inner(command.clone(), context).await {
            Ok(output) => Ok(output),
            Err(error) => {
                let _ = self
                    .jobs
                    .fail_reconciliation_job(command.job_id, &error)
                    .await;
                Err(error)
            }
        }
    }

    async fn run_command_inner(
        &self,
        command: DatasetReconciliationCommand,
        context: &dyn TaskContext,
    ) -> Result<DatasetReconciliationResult, String> {
        let job_id = command.job_id;
        if let Ok(Some(job)) = self.jobs.find_reconciliation_job_by_id(job_id).await {
            if job.status == "COMPLETED" {
                return Ok(DatasetReconciliationResult { job_id });
            }
        }
        let _ = self.jobs.start_reconciliation_job(job_id).await;
        if context.is_cancelled() {
            return Err("Dataset reconciliation cancelled".to_string());
        }
        context.heartbeat();
        if command.operation != "DELETE"
            && !self
                .lake
                .verify_lake_tables_exist(command.workspace_id, &command.requested_table_ids)
                .await?
        {
            return Err("A selected lake table no longer exists".to_string());
        }
        match command.operation.as_str() {
            "CREATE" => {
                self.datasets
                    .create(
                        command.dataset_id,
                        command.workspace_id,
                        command.requested_name.ok_or("Dataset name is missing")?,
                        command.requested_description,
                        command.requested_table_ids,
                    )
                    .await?;
            }
            "UPDATE" => {
                self.datasets
                    .update(
                        command.workspace_id,
                        command.dataset_id,
                        command.requested_description,
                        command.requested_table_ids,
                    )
                    .await?;
            }
            "DELETE" => {
                self.datasets
                    .delete(command.workspace_id, command.dataset_id)
                    .await?;
            }
            _ => return Err(format!("Unsupported operation: {}", command.operation)),
        }
        if let Some(outbox) = &self.outbox {
            let _ = outbox
                .record_event(&LakeChangeEvent::new(
                    command.workspace_id,
                    None,
                    LakeChangeType::DatasetMembershipChanged,
                    LakeProducerType::Dataset,
                    Some(command.dataset_id),
                    None,
                    None,
                ))
                .await;
        }
        self.jobs.complete_reconciliation_job(job_id).await?;
        Ok(DatasetReconciliationResult { job_id })
    }

    async fn run_inner(
        &self,
        job_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<DatasetReconciliationResult, String> {
        let job = match self.jobs.start_reconciliation_job(job_id).await? {
            Some(job) => job,
            None => self
                .jobs
                .find_reconciliation_job_by_id(job_id)
                .await?
                .ok_or_else(|| "Dataset reconciliation job not found".to_string())?,
        };
        if job.status == "COMPLETED" {
            return Ok(DatasetReconciliationResult { job_id });
        }
        if context.is_cancelled() {
            return Err("Dataset reconciliation cancelled".to_string());
        }
        context.heartbeat();
        let requested_ids: Vec<Uuid> =
            serde_json::from_value(job.requested_table_ids).map_err(|error| error.to_string())?;
        if job.operation != "DELETE"
            && !self
                .lake
                .verify_lake_tables_exist(job.workspace_id, &requested_ids)
                .await?
        {
            return Err("A selected lake table no longer exists".to_string());
        }
        match job.operation.as_str() {
            "CREATE" => {
                self.datasets
                    .create(
                        job.dataset_id,
                        job.workspace_id,
                        job.requested_name.ok_or("Dataset name is missing")?,
                        job.requested_description,
                        requested_ids,
                    )
                    .await?;
            }
            "UPDATE" => {
                self.datasets
                    .update(
                        job.workspace_id,
                        job.dataset_id,
                        job.requested_description,
                        requested_ids,
                    )
                    .await?;
            }
            "DELETE" => {
                self.datasets
                    .delete(job.workspace_id, job.dataset_id)
                    .await?;
            }
            _ => return Err("Invalid reconciliation operation".to_string()),
        }
        if let Some(outbox) = &self.outbox {
            let _ = outbox
                .record_event(&LakeChangeEvent::new(
                    job.workspace_id,
                    None,
                    LakeChangeType::DatasetMembershipChanged,
                    LakeProducerType::Dataset,
                    Some(job.dataset_id),
                    None,
                    None,
                ))
                .await;
        }
        self.jobs.complete_reconciliation_job(job_id).await?;
        Ok(DatasetReconciliationResult { job_id })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use chrono::Utc;
    use serde_json::json;
    use uuid::Uuid;

    use super::super::model::{
        Dataset, DatasetName, DatasetReconciliationJob as DatasetReconciliationJobRecord,
    };
    use super::super::repository::{MockDatasetJobRepository, MockDatasetRepository};
    use crate::modules::lake::repository::MockLakeRepository;
    use crate::shared::temporal::{TaskContext, UncancellableTask};
    use crate::shared::workload::{WorkloadClass, WorkloadLimiter, WorkloadPermit};

    use super::DatasetReconciliationService;

    struct Permit;
    impl WorkloadPermit for Permit {}
    struct Unlimited;
    #[async_trait::async_trait]
    impl WorkloadLimiter for Unlimited {
        async fn acquire(&self, _: WorkloadClass) -> Result<Box<dyn WorkloadPermit>, String> {
            Ok(Box::new(Permit))
        }
    }

    struct CancelledTask;
    impl TaskContext for CancelledTask {
        fn is_cancelled(&self) -> bool {
            true
        }
        fn heartbeat(&self) {}
    }

    fn job(job_id: Uuid, workspace_id: Uuid, dataset_id: Uuid) -> DatasetReconciliationJobRecord {
        DatasetReconciliationJobRecord {
            id: job_id,
            workspace_id,
            dataset_id,
            operation: "CREATE".into(),
            requested_name: Some("orders".into()),
            requested_description: Some("source".into()),
            requested_table_ids: json!([Uuid::nil()]),
            workflow_id: "workflow".into(),
            status: "RUNNING".into(),
            error_message: None,
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: None,
        }
    }

    fn service(
        jobs: MockDatasetJobRepository,
        datasets: MockDatasetRepository,
        lake: MockLakeRepository,
    ) -> DatasetReconciliationService {
        DatasetReconciliationService::new(
            Arc::new(jobs),
            Arc::new(datasets),
            Arc::new(lake),
            LimitedWorkloadService::new(Arc::new(Unlimited), WorkloadClass::Repository),
        )
    }

    #[tokio::test]
    async fn creates_the_dataset_after_validating_lake_membership() {
        let (job_id, workspace_id, dataset_id) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut jobs = MockDatasetJobRepository::new();
        let record = job(job_id, workspace_id, dataset_id);
        jobs.expect_start_reconciliation_job().returning(move |_| {
            let record = record.clone();
            Box::pin(async move { Ok(Some(record)) })
        });
        jobs.expect_complete_reconciliation_job()
            .returning(|_| Box::pin(async { Ok(()) }));
        let mut lake = MockLakeRepository::new();
        lake.expect_verify_lake_tables_exist()
            .returning(|_, _| Box::pin(async { Ok(true) }));
        let mut datasets = MockDatasetRepository::new();
        datasets
            .expect_create()
            .returning(move |id, ws, name, description, tables| {
                Box::pin(async move {
                    let dname = DatasetName::new(&name).unwrap();
                    Ok(Dataset::new(id, ws, dname, description, tables, Utc::now()))
                })
            });
        let result = service(jobs, datasets, lake)
            .run(job_id, &UncancellableTask)
            .await
            .unwrap();
        assert_eq!(result.job_id, job_id);
    }

    #[tokio::test]
    async fn records_a_terminal_failure_when_lake_membership_is_missing() {
        let (job_id, workspace_id, dataset_id) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut jobs = MockDatasetJobRepository::new();
        let record = job(job_id, workspace_id, dataset_id);
        jobs.expect_start_reconciliation_job().returning(move |_| {
            let record = record.clone();
            Box::pin(async move { Ok(Some(record)) })
        });
        jobs.expect_fail_reconciliation_job()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let mut lake = MockLakeRepository::new();
        lake.expect_verify_lake_tables_exist()
            .returning(|_, _| Box::pin(async { Ok(false) }));
        let result = service(jobs, MockDatasetRepository::new(), lake)
            .run(job_id, &UncancellableTask)
            .await;
        assert_eq!(
            result.unwrap_err(),
            "A selected lake table no longer exists"
        );
    }

    #[tokio::test]
    async fn applies_delete_without_revalidating_lake_membership() {
        let (job_id, workspace_id, dataset_id) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut jobs = MockDatasetJobRepository::new();
        let mut record = job(job_id, workspace_id, dataset_id);
        record.operation = "DELETE".into();
        record.requested_name = None;
        jobs.expect_start_reconciliation_job().returning(move |_| {
            let record = record.clone();
            Box::pin(async move { Ok(Some(record)) })
        });
        jobs.expect_complete_reconciliation_job()
            .returning(|_| Box::pin(async { Ok(()) }));
        let mut datasets = MockDatasetRepository::new();
        datasets
            .expect_delete()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        service(jobs, datasets, MockLakeRepository::new())
            .run(job_id, &UncancellableTask)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn fails_a_started_job_when_the_activity_is_cancelled() {
        let (job_id, workspace_id, dataset_id) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut jobs = MockDatasetJobRepository::new();
        let record = job(job_id, workspace_id, dataset_id);
        jobs.expect_start_reconciliation_job().returning(move |_| {
            let record = record.clone();
            Box::pin(async move { Ok(Some(record)) })
        });
        jobs.expect_fail_reconciliation_job()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let error = service(
            jobs,
            MockDatasetRepository::new(),
            MockLakeRepository::new(),
        )
        .run(job_id, &CancelledTask)
        .await
        .unwrap_err();
        assert_eq!(error, "Dataset reconciliation cancelled");
    }

    #[tokio::test]
    async fn applies_update_and_returns_completed_jobs_without_reapplying_them() {
        let (job_id, workspace_id, dataset_id) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut jobs = MockDatasetJobRepository::new();
        let mut record = job(job_id, workspace_id, dataset_id);
        record.operation = "UPDATE".into();
        record.requested_name = None;
        jobs.expect_start_reconciliation_job().returning(move |_| {
            let record = record.clone();
            Box::pin(async move { Ok(Some(record)) })
        });
        jobs.expect_complete_reconciliation_job()
            .returning(|_| Box::pin(async { Ok(()) }));
        let mut lake = MockLakeRepository::new();
        lake.expect_verify_lake_tables_exist()
            .returning(|_, _| Box::pin(async { Ok(true) }));
        let mut datasets = MockDatasetRepository::new();
        datasets
            .expect_update()
            .returning(move |ws, ds_id, description, tables| {
                Box::pin(async move {
                    let dname = DatasetName::new("orders").unwrap();
                    Ok(Dataset::new(
                        ds_id,
                        ws,
                        dname,
                        description,
                        tables,
                        Utc::now(),
                    ))
                })
            });
        service(jobs, datasets, lake)
            .run(job_id, &UncancellableTask)
            .await
            .unwrap();

        let mut recovered_jobs = MockDatasetJobRepository::new();
        let mut completed = job(job_id, workspace_id, dataset_id);
        completed.status = "COMPLETED".into();
        recovered_jobs
            .expect_start_reconciliation_job()
            .returning(|_| Box::pin(async { Ok(None) }));
        recovered_jobs
            .expect_find_reconciliation_job_by_id()
            .returning(move |_| {
                let completed = completed.clone();
                Box::pin(async move { Ok(Some(completed)) })
            });
        let result = service(
            recovered_jobs,
            MockDatasetRepository::new(),
            MockLakeRepository::new(),
        )
        .run(job_id, &UncancellableTask)
        .await
        .unwrap();
        assert_eq!(result.job_id, job_id);
    }

    #[test]
    fn dataset_reconciliation_command_validates_inputs() {
        let job_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let ds_id = Uuid::new_v4();

        let valid = DatasetReconciliationCommand::new(
            job_id,
            ws_id,
            ds_id,
            "CREATE",
            Some("my_dataset".into()),
            None,
            vec![Uuid::new_v4()],
        );
        assert!(valid.is_ok());

        assert!(DatasetReconciliationCommand::new(
            Uuid::nil(),
            ws_id,
            ds_id,
            "CREATE",
            Some("ds".into()),
            None,
            vec![]
        )
        .is_err());
        assert!(DatasetReconciliationCommand::new(
            job_id,
            Uuid::nil(),
            ds_id,
            "CREATE",
            Some("ds".into()),
            None,
            vec![]
        )
        .is_err());
        assert!(DatasetReconciliationCommand::new(
            job_id,
            ws_id,
            Uuid::nil(),
            "CREATE",
            Some("ds".into()),
            None,
            vec![]
        )
        .is_err());
        assert!(DatasetReconciliationCommand::new(
            job_id,
            ws_id,
            ds_id,
            "INVALID",
            Some("ds".into()),
            None,
            vec![]
        )
        .is_err());
        assert!(DatasetReconciliationCommand::new(
            job_id,
            ws_id,
            ds_id,
            "CREATE",
            None,
            None,
            vec![]
        )
        .is_err());
    }

    #[tokio::test]
    async fn run_command_executes_reconciliation_successfully() {
        let job_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let ds_id = Uuid::new_v4();
        let table_id = Uuid::new_v4();

        let cmd = DatasetReconciliationCommand::new(
            job_id,
            ws_id,
            ds_id,
            "CREATE",
            Some("orders_ds".into()),
            Some("description".into()),
            vec![table_id],
        )
        .unwrap();

        let mut jobs = MockDatasetJobRepository::new();
        jobs.expect_find_reconciliation_job_by_id()
            .returning(|_| Box::pin(async { Ok(None) }));
        jobs.expect_start_reconciliation_job()
            .returning(|_| Box::pin(async { Ok(None) }));
        jobs.expect_complete_reconciliation_job()
            .returning(|_| Box::pin(async { Ok(()) }));

        let mut lake = MockLakeRepository::new();
        lake.expect_verify_lake_tables_exist()
            .returning(|_, _| Box::pin(async { Ok(true) }));

        let mut datasets = MockDatasetRepository::new();
        datasets
            .expect_create()
            .returning(move |id, ws, name, desc, tables| {
                Box::pin(async move {
                    let dname = DatasetName::new(&name).unwrap();
                    Ok(Dataset::new(id, ws, dname, desc, tables, Utc::now()))
                })
            });

        let result = service(jobs, datasets, lake)
            .run_command(cmd, &UncancellableTask)
            .await
            .unwrap();
        assert_eq!(result.job_id, job_id);
    }
}
