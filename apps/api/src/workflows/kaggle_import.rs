use super::{activities::JobActivities, job_activity_options};
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KaggleImportInput {
    pub workspace_id: Uuid,
    pub job_id: Uuid,
    pub dataset_ref: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub max_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KaggleImportOutput {
    pub job_id: Uuid,
    pub raw_asset_id: Uuid,
    pub files_imported: usize,
}

#[workflow]
#[derive(Default)]
pub struct KaggleImportWorkflow;

#[workflow_methods]
impl KaggleImportWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: KaggleImportInput,
    ) -> WorkflowResult<KaggleImportOutput> {
        Ok(ctx
            .start_activity(
                JobActivities::run_kaggle_import,
                input.job_id,
                job_activity_options(15, 3),
            )
            .await?)
    }
}
