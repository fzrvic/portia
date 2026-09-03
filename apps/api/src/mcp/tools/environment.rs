use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};

use super::super::{
    error::{invalid, mcp_error, structured},
    types::{CreateEnvironmentInput, ExecuteSqlInput},
    McpServer,
};

impl McpServer {
    pub(super) async fn create_environment_impl(
        &self,
        Parameters(p): Parameters<CreateEnvironmentInput>,
    ) -> Result<CallToolResult, McpError> {
        let service = crate::application::EnvironmentApplicationService::with_dependencies(
            self.state.environment_repo.clone(),
            self.state.environment_schema_inspector.clone(),
            self.state.environment_database_provisioner.clone(),
            self.state.workspace_repo.clone(),
        );
        let item = service
            .create_environment(
                p.workspace_id,
                crate::application::ports::environment::CreateEnvironmentInput {
                    name: p.name,
                    provider_type: p.provider_type,
                    config: None,
                },
            )
            .await
            .map_err(mcp_error)?;
        structured(item)
    }

    pub(super) async fn execute_sql_impl(
        &self,
        Parameters(_): Parameters<ExecuteSqlInput>,
    ) -> Result<CallToolResult, McpError> {
        Err(invalid(
            "This tool requires an MCP client that advertises task support",
        ))
    }
}
