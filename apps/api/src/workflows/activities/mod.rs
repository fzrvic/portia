use std::sync::Arc;

use sqlx::PgPool;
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
use crate::infrastructure::temporal::dbt_runner::{DbtRunRequest, DbtRunResult};

mod dataset_reconciliation;
mod dbt_materialization;
mod google_drive_import;
mod kaggle_import;
mod lake_ingestion;
mod query_execution;
mod workspace_lake_refresh;

pub struct JobActivities {
    pub(super) pool: PgPool,
    pub(super) kaggle_slots: Arc<Semaphore>,
    pub(super) repository_slots: Arc<Semaphore>,
    pub(super) query_slots: Arc<Semaphore>,
}

impl JobActivities {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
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
