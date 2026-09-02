use super::super::{
    error::{invalid, mcp_error, structured},
    types::{
        CancelDbtMaterializationInput, CreateDbtProjectInput, DbtMaterializationRunResult,
        DbtModelInput, DbtModelResult, DbtProjectResult, DeleteDbtModelInput,
        DeleteDbtProjectInput, GetDbtMaterializationInput, StartDbtMaterializationInput,
        UpdateDbtProjectInput,
    },
    McpServer,
};
use crate::{
    application::dbt::DbtProjectApplicationService,
    domain::dbt::{DbtTestDefinition, ModelDefinition},
};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use uuid::Uuid;

fn service(server: &McpServer) -> DbtProjectApplicationService {
    DbtProjectApplicationService::new(
        server.state.dbt_project_repo.clone(),
        server.state.dbt_project_store.clone(),
    )
}
impl McpServer {
    pub(super) async fn cancel_dbt_materialization_impl(
        &self,
        Parameters(input): Parameters<CancelDbtMaterializationInput>,
    ) -> Result<CallToolResult, McpError> {
        let run = self
            .state
            .dbt_materialization_repo
            .find(input.workspace_id, input.run_id)
            .await
            .map_err(|error| mcp_error(error.to_string()))?
            .ok_or_else(|| invalid("dbt materialization run not found"))?;
        if !matches!(run.status.as_str(), "QUEUED" | "RUNNING") {
            return Err(invalid("dbt materialization is not active"));
        }
        self.state
            .temporal
            .cancel_workflow(&run.workflow_id)
            .await
            .map_err(mcp_error)?;
        self.state
            .dbt_materialization_repo
            .cancel(run.id, "dbt materialization cancelled by MCP request")
            .await
            .map_err(|error| mcp_error(error.to_string()))?;
        structured(DbtMaterializationRunResult::from(
            self.state
                .dbt_materialization_repo
                .find(input.workspace_id, run.id)
                .await
                .map_err(|error| mcp_error(error.to_string()))?
                .ok_or_else(|| invalid("dbt materialization run not found"))?,
        ))
    }
    pub(super) async fn create_dbt_project_impl(
        &self,
        Parameters(input): Parameters<CreateDbtProjectInput>,
    ) -> Result<CallToolResult, McpError> {
        structured(DbtProjectResult::from(
            service(self)
                .create_project(input.workspace_id, input.name, input.description)
                .await
                .map_err(mcp_error)?,
        ))
    }
    pub(super) async fn create_dbt_model_impl(
        &self,
        Parameters(input): Parameters<DbtModelInput>,
    ) -> Result<CallToolResult, McpError> {
        let definition = ModelDefinition::validate_with_tests(
            input.name,
            input.path,
            input.lake_table_name,
            input.sql,
            input
                .tests
                .into_iter()
                .map(|test| DbtTestDefinition {
                    kind: test.kind,
                    column: test.column,
                    values: test.values,
                })
                .collect(),
        )
        .map_err(invalid)?;
        structured(DbtModelResult::from(
            service(self)
                .create_model(input.workspace_id, input.project_id, definition)
                .await
                .map_err(mcp_error)?,
        ))
    }
    pub(super) async fn delete_dbt_project_impl(
        &self,
        Parameters(input): Parameters<DeleteDbtProjectInput>,
    ) -> Result<CallToolResult, McpError> {
        let project = self
            .state
            .dbt_project_repo
            .find_project(input.workspace_id, input.project_id)
            .await
            .map_err(|error| mcp_error(error.to_string()))?
            .ok_or_else(|| invalid("dbt project not found"))?;
        if !input.confirm || project.name != input.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        if self
            .state
            .dbt_project_repo
            .project_has_active_materialization(input.workspace_id, input.project_id)
            .await
            .map_err(|error| mcp_error(error.to_string()))?
        {
            return Err(invalid(
                "cannot delete a dbt project while a materialization is active",
            ));
        }
        let deleted = service(self)
            .delete_project(input.workspace_id, input.project_id)
            .await
            .map_err(mcp_error)?;
        structured(serde_json::json!({"deleted": deleted, "projectId": input.project_id}))
    }
    pub(super) async fn update_dbt_project_impl(
        &self,
        Parameters(input): Parameters<UpdateDbtProjectInput>,
    ) -> Result<CallToolResult, McpError> {
        let project = service(self)
            .update_project(
                input.workspace_id,
                input.project_id,
                input.name,
                input.description,
            )
            .await
            .map_err(mcp_error)?
            .ok_or_else(|| invalid("dbt project not found"))?;
        structured(DbtProjectResult::from(project))
    }
    pub(super) async fn update_dbt_model_impl(
        &self,
        Parameters(input): Parameters<DbtModelInput>,
    ) -> Result<CallToolResult, McpError> {
        let model_id = input
            .model_id
            .ok_or_else(|| invalid("model_id is required"))?;
        let definition = ModelDefinition::validate_with_tests(
            input.name,
            input.path,
            input.lake_table_name,
            input.sql,
            input
                .tests
                .into_iter()
                .map(|test| DbtTestDefinition {
                    kind: test.kind,
                    column: test.column,
                    values: test.values,
                })
                .collect(),
        )
        .map_err(invalid)?;
        let model = service(self)
            .update_model(input.workspace_id, input.project_id, model_id, definition)
            .await
            .map_err(mcp_error)?
            .ok_or_else(|| invalid("dbt model not found"))?;
        structured(DbtModelResult::from(model))
    }
    pub(super) async fn delete_dbt_model_impl(
        &self,
        Parameters(input): Parameters<DeleteDbtModelInput>,
    ) -> Result<CallToolResult, McpError> {
        let model = self
            .state
            .dbt_project_repo
            .find_model(input.workspace_id, input.project_id, input.model_id)
            .await
            .map_err(|error| mcp_error(error.to_string()))?
            .ok_or_else(|| invalid("dbt model not found"))?;
        if !input.confirm || model.name != input.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        if self
            .state
            .dbt_project_repo
            .has_active_materialization(input.workspace_id, input.project_id, input.model_id)
            .await
            .map_err(|error| mcp_error(error.to_string()))?
        {
            return Err(invalid(
                "cannot delete a dbt model while its materialization is active",
            ));
        }
        let deleted = service(self)
            .delete_model(input.workspace_id, input.project_id, input.model_id)
            .await
            .map_err(mcp_error)?;
        structured(serde_json::json!({"deleted": deleted, "modelId": input.model_id}))
    }

    pub(super) async fn start_dbt_materialization_impl(
        &self,
        Parameters(input): Parameters<StartDbtMaterializationInput>,
    ) -> Result<CallToolResult, McpError> {
        let model = self
            .state
            .dbt_project_repo
            .find_model(input.workspace_id, input.project_id, input.model_id)
            .await
            .map_err(|error| mcp_error(error.to_string()))?
            .ok_or_else(|| invalid("dbt model not found"))?;
        let revision_id = model
            .revision_id
            .ok_or_else(|| invalid("dbt model has no published revision"))?;
        let run_id = Uuid::new_v4();
        let run = self
            .state
            .dbt_materialization_repo
            .create(
                run_id,
                input.workspace_id,
                input.project_id,
                revision_id,
                input.model_id,
                &format!("dbt-materialization-{run_id}"),
            )
            .await
            .map_err(|error| mcp_error(error.to_string()))?;
        if run.id != run_id {
            return Err(invalid(format!(
                "a dbt materialization is already active for this workspace (run {})",
                run.id
            )));
        }
        if let Err(error) = self
            .state
            .temporal
            .start_dbt_materialization(
                crate::workflows::dbt_materialization::DbtMaterializationInput::legacy(run_id),
            )
            .await
        {
            let _ = self
                .state
                .dbt_materialization_repo
                .fail(run_id, &error)
                .await;
            return Err(mcp_error(format!(
                "Unable to start dbt materialization: {error}"
            )));
        }
        structured(DbtMaterializationRunResult::from(run))
    }

    pub(super) async fn get_dbt_materialization_impl(
        &self,
        Parameters(input): Parameters<GetDbtMaterializationInput>,
    ) -> Result<CallToolResult, McpError> {
        let run = self
            .state
            .dbt_materialization_repo
            .find(input.workspace_id, input.run_id)
            .await
            .map_err(|error| mcp_error(error.to_string()))?
            .ok_or_else(|| invalid("dbt materialization run not found"))?;
        structured(DbtMaterializationRunResult::from(run))
    }
}
