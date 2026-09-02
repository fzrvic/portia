use super::{
    activities::{JobActivities, LakeIngestionActivityInput},
    job_activity_options,
};
use crate::application::lake_ingestion::LakeIngestionCommand;
use serde::{Deserialize, Serialize};
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeIngestionInput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    #[serde(default)]
    pub raw_file_ids: Option<Vec<Uuid>>,
    #[serde(default)]
    pub table_names: Option<std::collections::HashMap<Uuid, String>>,
}

impl LakeIngestionInput {
    pub fn legacy(job_id: Uuid, workspace_id: Uuid) -> Self {
        Self {
            job_id,
            workspace_id,
            raw_file_ids: None,
            table_names: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeIngestionOutput {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub created_tables: usize,
}

#[workflow]
#[derive(Default)]
pub struct LakeIngestionWorkflow;

#[workflow_methods]
impl LakeIngestionWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: LakeIngestionInput,
    ) -> WorkflowResult<LakeIngestionOutput> {
        let activity_input = match (input.raw_file_ids, input.table_names) {
            (Some(raw_file_ids), Some(table_names)) => {
                let cmd = LakeIngestionCommand {
                    job_id: input.job_id,
                    workspace_id: input.workspace_id,
                    raw_file_ids,
                    table_names,
                };
                LakeIngestionActivityInput::Command(cmd)
            }
            _ => LakeIngestionActivityInput::Legacy(input.job_id),
        };

        Ok(ctx
            .start_activity(
                JobActivities::run_lake_import,
                activity_input,
                job_activity_options(15, 3),
            )
            .await?)
    }
}
