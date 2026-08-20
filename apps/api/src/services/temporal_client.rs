use std::{str::FromStr, time::Duration};

use temporalio_client::{
    Client, ClientOptions, Connection, ConnectionOptions, UntypedWorkflow, WorkflowCancelOptions,
    WorkflowStartOptions,
};
use temporalio_sdk_core::Url;

use crate::workflows::{
    dataset_reconciliation::{DatasetReconciliationInput, DatasetReconciliationWorkflow},
    dbt_materialization::{DbtMaterializationInput, DbtMaterializationWorkflow},
    google_drive_import::{GoogleDriveImportInput, GoogleDriveImportWorkflow},
    kaggle_import::{KaggleImportInput, KaggleImportWorkflow},
    lake_ingestion::{LakeIngestionInput, LakeIngestionWorkflow},
    query_execution::{QueryExecutionInput, QueryExecutionWorkflow},
    workspace_lake_refresh::{WorkspaceLakeRefreshInput, WorkspaceLakeRefreshWorkflow},
    JOB_TASK_QUEUE,
};

/// Port used by the lake-change application service.  It keeps orchestration
/// infrastructure replaceable in unit tests and at the bounded-context edge.
#[async_trait::async_trait]
pub trait WorkspaceLakeRefreshStarter: Send + Sync {
    async fn start_workspace_lake_refresh(
        &self,
        input: WorkspaceLakeRefreshInput,
    ) -> Result<String, String>;
}

#[derive(Clone)]
pub struct TemporalClient {
    client: Client,
}

impl TemporalClient {
    pub async fn connect(address: &str, namespace: &str) -> Result<Self, String> {
        let target = Url::from_str(address).map_err(|error| error.to_string())?;
        let connection = Connection::connect(
            ConnectionOptions::new(target)
                .identity("learnsql-api".to_string())
                .build(),
        )
        .await
        .map_err(|error| error.to_string())?;
        let client = Client::new(connection, ClientOptions::new(namespace).build())
            .map_err(|error| error.to_string())?;
        Ok(Self { client })
    }

    fn options(workflow_id: String, timeout: Duration) -> WorkflowStartOptions {
        WorkflowStartOptions::new(JOB_TASK_QUEUE, workflow_id)
            .execution_timeout(timeout)
            .build()
    }

    pub async fn start_kaggle_import(&self, input: KaggleImportInput) -> Result<String, String> {
        let workflow_id = format!("kaggle-import-{}", input.job_id);
        self.client
            .start_workflow(
                KaggleImportWorkflow::run,
                input,
                Self::options(workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(workflow_id)
    }

    pub async fn start_google_drive_import(
        &self,
        input: GoogleDriveImportInput,
    ) -> Result<String, String> {
        let workflow_id = format!("google-drive-import-{}", input.job_id);
        self.client
            .start_workflow(
                GoogleDriveImportWorkflow::run,
                input,
                Self::options(workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(workflow_id)
    }

    pub async fn start_lake_ingestion(&self, input: LakeIngestionInput) -> Result<String, String> {
        let workflow_id = format!("lake-import-{}", input.job_id);
        self.client
            .start_workflow(
                LakeIngestionWorkflow::run,
                input,
                Self::options(workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(workflow_id)
    }

    pub async fn start_dataset_reconciliation(
        &self,
        input: DatasetReconciliationInput,
    ) -> Result<String, String> {
        let workflow_id = format!("dataset-reconciliation-{}", input.job_id);
        self.client
            .start_workflow(
                DatasetReconciliationWorkflow::run,
                input,
                Self::options(workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(workflow_id)
    }

    pub async fn start_query_execution(
        &self,
        input: QueryExecutionInput,
    ) -> Result<String, String> {
        let workflow_id = format!("query-execution-{}", input.execution_id);
        self.client
            .start_workflow(
                QueryExecutionWorkflow::run,
                input,
                Self::options(workflow_id.clone(), Duration::from_secs(60 * 60)),
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(workflow_id)
    }
    pub async fn start_dbt_materialization(
        &self,
        input: DbtMaterializationInput,
    ) -> Result<String, String> {
        let workflow_id = format!("dbt-materialization-{}", input.run_id);
        self.client
            .start_workflow(
                DbtMaterializationWorkflow::run,
                input,
                Self::options(workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(workflow_id)
    }

    pub async fn start_workspace_lake_refresh(
        &self,
        input: WorkspaceLakeRefreshInput,
    ) -> Result<String, String> {
        let workflow_id = format!("workspace-lake-refresh-{}", input.job_id);
        self.client
            .start_workflow(
                WorkspaceLakeRefreshWorkflow::run,
                input,
                Self::options(workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(workflow_id)
    }

    pub async fn cancel_workflow(&self, workflow_id: &str) -> Result<(), String> {
        self.client
            .get_workflow_handle::<UntypedWorkflow>(workflow_id)
            .cancel(WorkflowCancelOptions::default())
            .await
            .map_err(|error| error.to_string())
    }
}

#[async_trait::async_trait]
impl WorkspaceLakeRefreshStarter for TemporalClient {
    async fn start_workspace_lake_refresh(
        &self,
        input: WorkspaceLakeRefreshInput,
    ) -> Result<String, String> {
        TemporalClient::start_workspace_lake_refresh(self, input).await
    }
}
