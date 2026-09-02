use std::sync::Arc;

use temporalio_macros::activities;
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use uuid::Uuid;

use super::{
    dataset_reconciliation::DatasetReconciliationOutput,
    google_drive_import::GoogleDriveImportOutput, kaggle_import::KaggleImportOutput,
    lake_ingestion::LakeIngestionOutput, query_execution::QueryExecutionOutput,
};
use crate::application::dbt_materialization::{DbtRunRequest, DbtRunResult};

mod dataset_reconciliation;
mod dbt_materialization;
mod google_drive_import;
mod kaggle_import;
mod lake_ingestion;
mod query_execution;
mod task_context;
mod workspace_lake_refresh;

pub struct JobActivities {
    pub(super) workspace_lake_refresh_service:
        crate::application::workspace_lake_refresh::WorkspaceLakeRefreshService,
    pub(super) dbt_materialization_service:
        crate::application::dbt_materialization::DbtMaterializationService,
    pub(super) lake_ingestion_service: crate::application::lake_ingestion::LakeIngestionService,
    pub(super) dataset_reconciliation_service:
        crate::application::dataset_reconciliation::DatasetReconciliationService,
    pub(super) kaggle_raw_import_service:
        crate::application::raw_import::kaggle::KaggleRawImportService,
    pub(super) google_drive_raw_import_service:
        crate::application::raw_import::google_drive::GoogleDriveRawImportService,
    pub(super) query_execution_runner_service:
        crate::application::query_execution_runner::QueryExecutionRunnerService,
}

impl JobActivities {
    pub fn new(
        workspace_lake_refresh_service: crate::application::workspace_lake_refresh::WorkspaceLakeRefreshService,
        dbt_materialization_service: crate::application::dbt_materialization::DbtMaterializationService,
        lake_ingestion_service: crate::application::lake_ingestion::LakeIngestionService,
        dataset_reconciliation_service: crate::application::dataset_reconciliation::DatasetReconciliationService,
        kaggle_raw_import_service: crate::application::raw_import::kaggle::KaggleRawImportService,
        google_drive_raw_import_service: crate::application::raw_import::google_drive::GoogleDriveRawImportService,
        query_execution_runner_service: crate::application::query_execution_runner::QueryExecutionRunnerService,
    ) -> Self {
        Self {
            workspace_lake_refresh_service,
            dbt_materialization_service,
            lake_ingestion_service,
            dataset_reconciliation_service,
            kaggle_raw_import_service,
            google_drive_raw_import_service,
            query_execution_runner_service,
        }
    }
}

pub(super) fn activity_error(error: impl ToString) -> ActivityError {
    ActivityError::from(std::io::Error::other(error.to_string()))
}

pub use dataset_reconciliation::DatasetReconciliationActivityInput;
pub use dbt_materialization::DbtMaterializationPrepareActivityInput;
pub use google_drive_import::GoogleDriveImportActivityInput;
pub use kaggle_import::KaggleImportActivityInput;
pub use lake_ingestion::LakeIngestionActivityInput;
pub use query_execution::QueryExecutionActivityInput;
pub use workspace_lake_refresh::WorkspaceLakeRefreshActivityInput;

/// Temporal requires one activity registration host. Keep its public methods
/// stable while each bounded context owns its executable implementation.
#[activities]
impl JobActivities {
    #[activity]
    pub async fn run_kaggle_import(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: KaggleImportActivityInput,
    ) -> Result<KaggleImportOutput, ActivityError> {
        kaggle_import::run(self, ctx, input).await
    }

    #[activity]
    pub async fn run_google_drive_import(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: GoogleDriveImportActivityInput,
    ) -> Result<GoogleDriveImportOutput, ActivityError> {
        google_drive_import::run(self, ctx, input).await
    }

    #[activity]
    pub async fn run_lake_import(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: LakeIngestionActivityInput,
    ) -> Result<LakeIngestionOutput, ActivityError> {
        lake_ingestion::run(self, ctx, input).await
    }

    #[activity]
    pub async fn run_dataset_reconciliation(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: DatasetReconciliationActivityInput,
    ) -> Result<DatasetReconciliationOutput, ActivityError> {
        dataset_reconciliation::run(self, ctx, input).await
    }

    #[activity]
    pub async fn run_query_execution(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: QueryExecutionActivityInput,
    ) -> Result<QueryExecutionOutput, ActivityError> {
        query_execution::run(self, ctx, input).await
    }

    #[activity]
    pub async fn prepare_dbt_materialization(
        self: Arc<Self>,
        ctx: ActivityContext,
        input: DbtMaterializationPrepareActivityInput,
    ) -> Result<DbtRunRequest, ActivityError> {
        dbt_materialization::prepare(self, ctx, input).await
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
        input: WorkspaceLakeRefreshActivityInput,
    ) -> Result<(), ActivityError> {
        workspace_lake_refresh::run(self, ctx, input).await
    }
}
