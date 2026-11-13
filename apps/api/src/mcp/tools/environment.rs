use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};

use crate::mcp::types::{CreateEnvironmentInput as McpCreateEnvironmentInput, ExecuteSqlInput};
use crate::mcp::McpServer;
use crate::shared::error::{mcp_error, mcp_invalid, mcp_structured};

use crate::modules::environments::model::CreateEnvironmentInput;
use crate::modules::environments::service::EnvironmentService;

impl McpServer {
    pub(super) async fn create_environment_impl(
        &self,
        Parameters(p): Parameters<McpCreateEnvironmentInput>,
    ) -> Result<CallToolResult, McpError> {
        let service = EnvironmentService::with_dependencies(
            self.state.environment_repo.clone(),
            self.state.environment_schema_inspector.clone(),
            self.state.environment_database_provisioner.clone(),
        );
        let item = service
            .create_environment(
                p.workspace_id,
                CreateEnvironmentInput {
                    name: p.name,
                    provider_type: p.provider_type,
                    config: None,
                },
            )
            .await
            .map_err(mcp_error)?;
        mcp_structured(item)
    }

    pub(super) async fn execute_sql_impl(
        &self,
        Parameters(_): Parameters<ExecuteSqlInput>,
    ) -> Result<CallToolResult, McpError> {
        Err(mcp_invalid(
            "This tool requires an MCP client that advertises task support",
        ))
    }
}
