use super::{
    activities::{GoogleDriveImportActivityInput, JobActivities},
    job_activity_options,
};
use crate::modules::raw_assets::google_drive::runner::GoogleDriveRawImportCommand;
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleDriveImportInput {
    pub workspace_id: Uuid,
    pub job_id: Uuid,
    pub file_id: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub max_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleDriveImportOutput {
    pub job_id: Uuid,
    pub raw_asset_id: Uuid,
    pub files_imported: usize,
}

#[workflow]
#[derive(Default)]
pub struct GoogleDriveImportWorkflow;

#[workflow_methods]
impl GoogleDriveImportWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: GoogleDriveImportInput,
    ) -> WorkflowResult<GoogleDriveImportOutput> {
        let command = GoogleDriveRawImportCommand {
            job_id: input.job_id,
            workspace_id: input.workspace_id,
            file_id: input.file_id,
            file_name: input.file_name,
            display_name: input.display_name,
            description: input.description,
            source_metadata: input.source_metadata,
            max_bytes: input.max_bytes,
        };

        Ok(ctx
            .start_activity(
                JobActivities::run_google_drive_import,
                GoogleDriveImportActivityInput::Command(command),
                job_activity_options(15, 3),
            )
            .await?)
    }
}
