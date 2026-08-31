use std::sync::Arc;

use temporalio_macros::activities;
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::{
    dataset_reconciliation::DatasetReconciliationOutput,
    google_drive_import::GoogleDriveImportOutput, kaggle_import::KaggleImportOutput,
    lake_ingestion::LakeIngestionOutput, query_execution::QueryExecutionOutput,
    workspace_lake_refresh::WorkspaceLakeRefreshInput,
};
use crate::application::ports::{
    dataset::{DatasetJobRepository, DatasetRepository},
    dbt::{DbtMaterializationRepository, DbtProjectRepository},
    dbt_runner::{DbtRunRequest, DbtRunResult},
    environment::EnvironmentRepository,
    google_drive_job::{GoogleDriveImporter, GoogleDriveJobRepository},
    lake::{LakeCatalogManager, LakeJobRepository, LakeRepository},
    lake_change_outbox::LakeChangeOutboxRepository,
    object_store::ObjectStore,
    observability::TelemetryRecorder,
    query_execution::{QueryEngineExecutor, QueryExecutionRepository},
    raw::{RawRepository, RawStorageManager},
    raw_job::{KaggleImporter, RawJobRepository},
    workspace_lake_refresh::{LakeEnvironmentReconciler, WorkspaceLakeRefreshRepository},
};

mod dataset_reconciliation;
mod dbt_materialization;
mod google_drive_import;
mod kaggle_import;
mod lake_ingestion;
mod query_execution;
mod workspace_lake_refresh;

pub struct JobActivities {
    pub(super) workspace_lake_refresh_service:
        crate::application::workspace_lake_refresh::WorkspaceLakeRefreshService,
    pub(super) dbt_lake_promotion_service:
        crate::application::dbt_lake_promotion::DbtLakePromotionService,
    pub(super) lake_ingestion_service: crate::application::lake_ingestion::LakeIngestionService,
    pub(super) dataset_repo: Arc<dyn DatasetRepository>,
    pub(super) dataset_job_repo: Arc<dyn DatasetJobRepository>,
    pub(super) dbt_materialization_repo: Arc<dyn DbtMaterializationRepository>,
    pub(super) dbt_project_repo: Arc<dyn DbtProjectRepository>,
    pub(super) google_drive_job_repo: Arc<dyn GoogleDriveJobRepository>,
    pub(super) lake_repo: Arc<dyn LakeRepository>,
    pub(super) query_execution_repo: Arc<dyn QueryExecutionRepository>,
    pub(super) raw_job_repo: Arc<dyn RawJobRepository>,
    pub(super) google_drive_importer: Arc<dyn GoogleDriveImporter>,
    pub(super) kaggle_importer: Arc<dyn KaggleImporter>,
    pub(super) query_engine_executor: Arc<dyn QueryEngineExecutor>,
    pub(super) kaggle_slots: Arc<Semaphore>,
    pub(super) repository_slots: Arc<Semaphore>,
    pub(super) query_slots: Arc<Semaphore>,
}

impl JobActivities {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        dataset_repo: Arc<dyn DatasetRepository>,
        dataset_job_repo: Arc<dyn DatasetJobRepository>,
        dbt_materialization_repo: Arc<dyn DbtMaterializationRepository>,
        dbt_project_repo: Arc<dyn DbtProjectRepository>,
        environment_repo: Arc<dyn EnvironmentRepository>,
        google_drive_job_repo: Arc<dyn GoogleDriveJobRepository>,
        lake_repo: Arc<dyn LakeRepository>,
        lake_job_repo: Arc<dyn LakeJobRepository>,
        lake_change_outbox_repo: Arc<dyn LakeChangeOutboxRepository>,
        query_execution_repo: Arc<dyn QueryExecutionRepository>,
        raw_repo: Arc<dyn RawRepository>,
        raw_job_repo: Arc<dyn RawJobRepository>,
        workspace_lake_refresh_repo: Arc<dyn WorkspaceLakeRefreshRepository>,
        lake_catalog_manager: Arc<dyn LakeCatalogManager>,
        lake_environment_reconciler: Arc<dyn LakeEnvironmentReconciler>,
        object_store: Arc<dyn ObjectStore>,
        raw_storage: Arc<dyn RawStorageManager>,
        workspace_lock_manager: Arc<
            dyn crate::application::ports::workspace_lake_refresh::WorkspaceLockManager,
        >,
        google_drive_importer: Arc<dyn GoogleDriveImporter>,
        kaggle_importer: Arc<dyn KaggleImporter>,
        query_engine_executor: Arc<dyn QueryEngineExecutor>,
        telemetry_recorder: Arc<dyn TelemetryRecorder>,
    ) -> Self {
        let workspace_lake_refresh_service =
            crate::application::workspace_lake_refresh::WorkspaceLakeRefreshService::new(
                workspace_lake_refresh_repo.clone(),
                dataset_repo.clone(),
                lake_repo.clone(),
                environment_repo.clone(),
                lake_change_outbox_repo.clone(),
                lake_environment_reconciler.clone(),
                workspace_lock_manager.clone(),
                telemetry_recorder.clone(),
            );
        let dbt_lake_promotion_service =
            crate::application::dbt_lake_promotion::DbtLakePromotionService::new(
                dbt_materialization_repo.clone(),
                dbt_project_repo.clone(),
                lake_repo.clone(),
                lake_catalog_manager.clone(),
                object_store.clone(),
                telemetry_recorder.clone(),
            );
        let lake_ingestion_service = crate::application::lake_ingestion::LakeIngestionService::new(
            lake_job_repo.clone(),
            raw_repo.clone(),
            raw_storage.clone(),
            lake_catalog_manager.clone(),
            lake_repo.clone(),
        );
        Self {
            workspace_lake_refresh_service,
            dbt_lake_promotion_service,
            lake_ingestion_service,
            dataset_repo,
            dataset_job_repo,
            dbt_materialization_repo,
            dbt_project_repo,
            google_drive_job_repo,
            lake_repo,
            query_execution_repo,
            raw_job_repo,
            google_drive_importer,
            kaggle_importer,
            query_engine_executor,
            kaggle_slots: Arc::new(Semaphore::new(1)),
            repository_slots: Arc::new(Semaphore::new(1)),
            query_slots: Arc::new(Semaphore::new(2)),
        }
    }
}

pub(super) fn activity_error(error: impl ToString) -> ActivityError {
    ActivityError::from(std::io::Error::other(error.to_string()))
}

/// Temporal requires one activity registration host. Keep its public methods
/// stable while each bounded context owns its executable implementation.
#[activities]
impl JobActivities {
    #[activity]
    pub async fn run_kaggle_import(
        self: Arc<Self>,
        ctx: ActivityContext,
        job_id: Uuid,
    ) -> Result<KaggleImportOutput, ActivityError> {
        kaggle_import::run(self, ctx, job_id).await
    }

    #[activity]
    pub async fn run_google_drive_import(
        self: Arc<Self>,
        ctx: ActivityContext,
        job_id: Uuid,
    ) -> Result<GoogleDriveImportOutput, ActivityError> {
        google_drive_import::run(self, ctx, job_id).await
    }

    #[activity]
    pub async fn run_lake_import(
        self: Arc<Self>,
        ctx: ActivityContext,
        job_id: Uuid,
    ) -> Result<LakeIngestionOutput, ActivityError> {
        lake_ingestion::run(self, ctx, job_id).await
    }

    #[activity]
    pub async fn run_dataset_reconciliation(
        self: Arc<Self>,
        ctx: ActivityContext,
        job_id: Uuid,
    ) -> Result<DatasetReconciliationOutput, ActivityError> {
        dataset_reconciliation::run(self, ctx, job_id).await
    }

    #[activity]
    pub async fn run_query_execution(
        self: Arc<Self>,
        ctx: ActivityContext,
        execution_id: Uuid,
    ) -> Result<QueryExecutionOutput, ActivityError> {
        query_execution::run(self, ctx, execution_id).await
    }

    #[activity]
    pub async fn prepare_dbt_materialization(
        self: Arc<Self>,
        ctx: ActivityContext,
        run_id: Uuid,
    ) -> Result<DbtRunRequest, ActivityError> {
        dbt_materialization::prepare(self, ctx, run_id).await
    }

    #[activity]
    pub async fn promote_dbt_materialization(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: (Uuid, DbtRunResult),
    ) -> Result<(), ActivityError> {
        dbt_materialization::promote(self, ctx, input).await
    }

    #[activity]
    pub async fn fail_dbt_materialization(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: (Uuid, String),
    ) -> Result<(), ActivityError> {
        dbt_materialization::fail(self, ctx, input).await
    }

    #[activity]
    pub async fn run_workspace_lake_refresh(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: WorkspaceLakeRefreshInput,
    ) -> Result<(), ActivityError> {
        workspace_lake_refresh::run(self, ctx, input).await
    }
}
