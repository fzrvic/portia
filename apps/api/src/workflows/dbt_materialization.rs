use super::{
    activities::{DbtMaterializationPrepareActivityInput, JobActivities},
    dbt_materialization_activity_options, dbt_runner_activity_options,
};
use crate::application::{
    dbt_materialization::DbtMaterializationCommand,
    ports::dbt_runner::{DbtRunRequest, DbtRunResult},
};

use serde::{Deserialize, Serialize};
use temporalio_macros::{activity_definitions, workflow, workflow_methods};
use temporalio_sdk::{activities::ActivityError, WorkflowContext, WorkflowResult};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbtMaterializationInput {
    pub run_id: Uuid,
    #[serde(default)]
    pub workspace_id: Option<Uuid>,
    #[serde(default)]
    pub project_id: Option<Uuid>,
    #[serde(default)]
    pub model_id: Option<Uuid>,
    #[serde(default)]
    pub revision_id: Option<Uuid>,
}

impl DbtMaterializationInput {
    pub fn legacy(run_id: Uuid) -> Self {
        Self {
            run_id,
            workspace_id: None,
            project_id: None,
            model_id: None,
            revision_id: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbtMaterializationOutput {
    pub run_id: Uuid,
}

#[workflow]
#[derive(Default)]
pub struct DbtMaterializationWorkflow;

/// Typed declaration for the activity implemented by apps/dbt-runner. Keeping
/// it here makes the cross-language wire contract visible to the workflow
/// without registering an executable Rust activity on that task queue.
pub struct PythonDbtRunnerActivities;

#[activity_definitions]
impl PythonDbtRunnerActivities {
    #[activity(name = "learnsql.dbt.execute")]
    fn execute(_request: DbtRunRequest) -> Result<DbtRunResult, ActivityError> {
        unimplemented!()
    }
}

#[workflow_methods]
impl DbtMaterializationWorkflow {
    #[run]
    pub async fn run(
        ctx: &mut WorkflowContext<Self>,
        input: DbtMaterializationInput,
    ) -> WorkflowResult<DbtMaterializationOutput> {
        let prepare_input = match (
            input.workspace_id,
            input.project_id,
            input.model_id,
            input.revision_id,
        ) {
            (Some(workspace_id), Some(project_id), Some(model_id), Some(revision_id)) => {
                let cmd = DbtMaterializationCommand {
                    run_id: input.run_id,
                    workspace_id,
                    project_id,
                    model_id,
                    revision_id,
                };
                DbtMaterializationPrepareActivityInput::Command(cmd)
            }
            _ => DbtMaterializationPrepareActivityInput::Legacy(input.run_id),
        };

        let request = ctx
            .start_activity(
                JobActivities::prepare_dbt_materialization,
                prepare_input,
                dbt_materialization_activity_options(),
            )
            .await?;
        let result = match ctx
            .start_activity(
                PythonDbtRunnerActivities::execute,
                request,
                dbt_runner_activity_options(),
            )
            .await
        {
            Ok(result) => result,
            Err(error) => {
                // The Python worker cannot mutate durable run state. Record its
                // terminal failure in Rust before the workflow reports failure.
                ctx.start_activity(
                    JobActivities::fail_dbt_materialization,
                    (input.run_id, error.to_string()),
                    dbt_materialization_activity_options(),
                )
                .await?;
                return Err(error.into());
            }
        };
        ctx.start_activity(
            JobActivities::promote_dbt_materialization,
            (input.run_id, result),
            dbt_materialization_activity_options(),
        )
        .await?;
        Ok(DbtMaterializationOutput {
            run_id: input.run_id,
        })
    }
}
