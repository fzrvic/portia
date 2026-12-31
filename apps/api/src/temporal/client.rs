use std::{str::FromStr, time::Duration};
use uuid::Uuid;

use temporalio_client::{
    Client, ClientOptions, Connection, ConnectionOptions, UntypedWorkflow, WorkflowCancelOptions,
    WorkflowStartOptions,
};
use temporalio_sdk_core::Url;

use crate::datasets::materialization::WorkspaceLakeRefreshStarter;
use crate::workflows::{
    dataset_reconciliation::{DatasetReconciliationInput, DatasetReconciliationWorkflow},
    dbt_materialization::{DbtMaterializationInput, DbtMaterializationWorkflow},
    google_drive_import::{GoogleDriveImportInput, GoogleDriveImportWorkflow},
    kaggle_import::{KaggleImportInput, KaggleImportWorkflow},
    lake_ingestion::{LakeIngestionInput, LakeIngestionWorkflow},
    query_execution::{QueryExecutionInput, QueryExecutionWorkflow},
    workspace_lake_refresh::{WorkspaceLakeRefreshInput, WorkspaceLakeRefreshWorkflow},
    url_import::UrlImportWorkflow, JOB_TASK_QUEUE,
};

#[derive(Clone)]
pub struct TemporalClient {
    client: Client,
}

impl TemporalClient {
    pub async fn connect(address: &str, namespace: &str) -> Result<Self, String> {
        let target = Url::from_str(address).map_err(|error| error.to_string())?;
        let connection = Connection::connect(
            ConnectionOptions::new(target)
                .identity("portia-api".to_string())
                .build(),
        )
        .await
        .map_err(|error| error.to_string())?;
        let client = Client::new(connection, ClientOptions::new(namespace).build())
            .map_err(|error| error.to_string())?;
        Ok(Self { client })
    }

    fn options(workflow_id: String, timeout: Duration) -> WorkflowStartOptions {
        Self::options_for_queue(JOB_TASK_QUEUE, workflow_id, timeout)
    }

    fn options_for_queue(
        task_queue: &str,
        workflow_id: String,
        timeout: Duration,
    ) -> WorkflowStartOptions {
        WorkflowStartOptions::new(task_queue, workflow_id)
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

#[async_trait::async_trait]
impl crate::datasets::workflow::DatasetWorkflowLauncher for TemporalClient {
    async fn start_reconciliation(&self, workspace_id: Uuid, job_id: Uuid) -> Result<(), String> {
        self.start_dataset_reconciliation(
            crate::workflows::dataset_reconciliation::DatasetReconciliationInput::legacy(
                job_id,
                workspace_id,
            ),
        )
        .await
        .map(|_| ())
    }
}

#[async_trait::async_trait]
impl crate::lake::workflow::LakeWorkflowLauncher for TemporalClient {
    async fn start_ingestion(&self, workspace_id: Uuid, job_id: Uuid) -> Result<(), String> {
        self.start_lake_ingestion(
            crate::workflows::lake_ingestion::LakeIngestionInput::legacy(job_id, workspace_id),
        )
        .await
        .map(|_| ())
    }
}

#[async_trait::async_trait]
impl crate::temporal::task_dispatch::WorkflowLauncher for TemporalClient {
    async fn launch_workflow(
        &self,
        envelope: &crate::temporal::task_dispatch::WorkflowDispatchEnvelope,
    ) -> Result<String, crate::temporal::task_dispatch::WorkflowLaunchError> {
        use crate::temporal::routing::DispatchOrchestrator;
        use crate::temporal::task_dispatch::WorkflowLaunchError;
        use crate::temporal::task_identity::DurableTaskKind;

        if envelope.orchestrator != DispatchOrchestrator::Rust
            || envelope.task_queue != JOB_TASK_QUEUE
        {
            return Err(WorkflowLaunchError::Failed(format!(
                "Rust launcher refused workflow routed to {}:{}",
                envelope.orchestrator, envelope.task_queue
            )));
        }

        let expected_workflow_id = envelope.task_kind.format_workflow_id(envelope.task_id);
        if envelope.workflow_id != expected_workflow_id {
            return Err(WorkflowLaunchError::Failed(format!(
                "Envelope workflow_id '{}' does not match expected '{}'",
                envelope.workflow_id, expected_workflow_id
            )));
        }

        let workflow_id = envelope.workflow_id.clone();
        let queue = envelope.task_queue.as_str();

        let res = match envelope.task_kind {
            DurableTaskKind::QueryExecution => {
                let input: QueryExecutionInput =
                    serde_json::from_value(envelope.command_payload.clone()).map_err(|e| {
                        WorkflowLaunchError::Failed(format!("Invalid query execution payload: {e}"))
                    })?;
                self.client
                    .start_workflow(
                        QueryExecutionWorkflow::run,
                        input,
                        Self::options_for_queue(queue, workflow_id.clone(), Duration::from_secs(60 * 60)),
                    )
                    .await
                    .map(|_| workflow_id)
                    .map_err(|error| error.to_string())
            }
            DurableTaskKind::DatasetReconciliation => {
                let input: DatasetReconciliationInput =
                    serde_json::from_value(envelope.command_payload.clone()).map_err(|e| {
                        WorkflowLaunchError::Failed(format!(
                            "Invalid dataset reconciliation payload: {e}"
                        ))
                    })?;
                self.client
                    .start_workflow(
                        DatasetReconciliationWorkflow::run,
                        input,
                        Self::options_for_queue(queue, workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
                    )
                    .await
                    .map(|_| workflow_id)
                    .map_err(|error| error.to_string())
            }
            DurableTaskKind::LakeIngestion => {
                let input: LakeIngestionInput =
                    serde_json::from_value(envelope.command_payload.clone()).map_err(|e| {
                        WorkflowLaunchError::Failed(format!("Invalid lake ingestion payload: {e}"))
                    })?;
                self.client
                    .start_workflow(
                        LakeIngestionWorkflow::run,
                        input,
                        Self::options_for_queue(queue, workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
                    )
                    .await
                    .map(|_| workflow_id)
                    .map_err(|error| error.to_string())
            }
            DurableTaskKind::WorkspaceLakeRefresh => {
                let input: WorkspaceLakeRefreshInput =
                    serde_json::from_value(envelope.command_payload.clone()).map_err(|e| {
                        WorkflowLaunchError::Failed(format!(
                            "Invalid workspace lake refresh payload: {e}"
                        ))
                    })?;
                self.client
                    .start_workflow(
                        WorkspaceLakeRefreshWorkflow::run,
                        input,
                        Self::options_for_queue(queue, workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
                    )
                    .await
                    .map(|_| workflow_id)
                    .map_err(|error| error.to_string())
            }
            DurableTaskKind::KaggleRawImport => {
                let input: KaggleImportInput =
                    serde_json::from_value(envelope.command_payload.clone()).map_err(|e| {
                        WorkflowLaunchError::Failed(format!(
                            "Invalid kaggle raw import payload: {e}"
                        ))
                    })?;
                self.client
                    .start_workflow(
                        KaggleImportWorkflow::run,
                        input,
                        Self::options_for_queue(queue, workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
                    )
                    .await
                    .map(|_| workflow_id)
                    .map_err(|error| error.to_string())
            }
            DurableTaskKind::GoogleDriveRawImport => {
                let input: GoogleDriveImportInput =
                    serde_json::from_value(envelope.command_payload.clone()).map_err(|e| {
                        WorkflowLaunchError::Failed(format!(
                            "Invalid google drive raw import payload: {e}"
                        ))
                    })?;
                self.client
                    .start_workflow(
                        GoogleDriveImportWorkflow::run,
                        input,
                        Self::options_for_queue(queue, workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
                    )
                    .await
                    .map(|_| workflow_id)
                    .map_err(|error| error.to_string())
            }
            DurableTaskKind::UrlRawImport => {
                let input: crate::raw_assets::url::model::UrlImportIdentity =
                    serde_json::from_value(envelope.command_payload.clone()).map_err(|_| {
                        WorkflowLaunchError::Failed("Invalid URL import payload".into())
                    })?;
                self.client
                    .start_workflow(
                        UrlImportWorkflow::run,
                        input,
                        Self::options_for_queue(queue, workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
                    )
                    .await
                    .map(|_| workflow_id)
                    .map_err(|error| error.to_string())
            }
            DurableTaskKind::DbtMaterialization => {
                let input: DbtMaterializationInput =
                    serde_json::from_value(envelope.command_payload.clone()).map_err(|e| {
                        WorkflowLaunchError::Failed(format!(
                            "Invalid dbt materialization payload: {e}"
                        ))
                    })?;
                self.client
                    .start_workflow(
                        DbtMaterializationWorkflow::run,
                        input,
                        Self::options_for_queue(queue, workflow_id.clone(), Duration::from_secs(2 * 60 * 60)),
                    )
                    .await
                    .map(|_| workflow_id)
                    .map_err(|error| error.to_string())
            }
        };

        match res {
            Ok(wf_id) => Ok(wf_id),
            Err(err) => {
                if err.contains("WorkflowAlreadyStarted")
                    || err.contains("AlreadyStarted")
                    || err.contains("Workflow execution is already running")
                {
                    Err(WorkflowLaunchError::AlreadyStarted(err))
                } else {
                    Err(WorkflowLaunchError::Failed(err))
                }
            }
        }
    }
}

#[async_trait::async_trait]
impl crate::query_execution::workflow::QueryWorkflowLauncher for TemporalClient {
    async fn start_query_execution(
        &self,
        execution_id: Uuid,
        workspace_id: Uuid,
        environment_provider: String,
        environment_db_path: String,
        sql_text: String,
        purpose: String,
    ) -> Result<(), String> {
        self.start_query_execution(crate::workflows::query_execution::QueryExecutionInput {
            execution_id,
            workspace_id,
            environment_provider,
            environment_db_path,
            sql_text,
            purpose,
        })
        .await
        .map(|_| ())
    }
}

#[async_trait::async_trait]
impl crate::temporal::workflow_execution::WorkflowCanceller for TemporalClient {
    async fn cancel_workflow(&self, workflow_id: &str) -> Result<(), String> {
        TemporalClient::cancel_workflow(self, workflow_id).await
    }
}

#[async_trait::async_trait]
impl crate::temporal::workflow_execution::WorkflowStatusDescriber for TemporalClient {
    async fn describe_workflow(
        &self,
        workflow_id: &str,
    ) -> Result<crate::temporal::workflow_execution::WorkflowExecutionDesc, String> {
        use crate::temporal::workflow_execution::{
            WorkflowExecutionDesc, WorkflowExecutionStatus,
        };
        let handle = self
            .client
            .get_workflow_handle::<UntypedWorkflow>(workflow_id);
        match handle
            .describe(temporalio_client::WorkflowDescribeOptions::default())
            .await
        {
            Ok(desc) => {
                use temporalio_common::protos::temporal::api::enums::v1::WorkflowExecutionStatus as ProtoStatus;
                let status = match desc.status() {
                    ProtoStatus::Running => WorkflowExecutionStatus::Running,
                    ProtoStatus::Completed => WorkflowExecutionStatus::Completed,
                    ProtoStatus::Failed => WorkflowExecutionStatus::Failed,
                    ProtoStatus::Canceled => WorkflowExecutionStatus::Cancelled,
                    ProtoStatus::Terminated => WorkflowExecutionStatus::Terminated,
                    ProtoStatus::TimedOut => WorkflowExecutionStatus::TimedOut,
                    _ => WorkflowExecutionStatus::Running,
                };
                Ok(WorkflowExecutionDesc {
                    workflow_id: workflow_id.to_string(),
                    status,
                    error_message: None,
                })
            }
            Err(err) => {
                let err_str = err.to_string();
                if err_str.contains("NotFound") || err_str.contains("not found") {
                    Ok(WorkflowExecutionDesc {
                        workflow_id: workflow_id.to_string(),
                        status: WorkflowExecutionStatus::NotFound,
                        error_message: Some(err_str),
                    })
                } else {
                    Err(err_str)
                }
            }
        }
    }
}
