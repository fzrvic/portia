use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use serde_json::json;

use crate::mcp::types::{CreateWorkspaceInput, DeleteWorkspaceInput};
use crate::mcp::McpServer;
use crate::shared::error::{mcp_error, mcp_invalid, mcp_structured};

use crate::modules::workspaces::service::WorkspaceService;

fn workspace_service(server: &McpServer) -> WorkspaceService {
    WorkspaceService::with_dependencies(
        server.state.workspace_repo.clone(),
        server.state.workspace_cleaner.clone(),
        server.state.environment_repo.clone(),
        server.state.environment_database_provisioner.clone(),
    )
}

impl McpServer {
    pub(super) async fn create_workspace_impl(
        &self,
        Parameters(p): Parameters<CreateWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = workspace_service(self)
            .create_workspace(&p.name, p.description.as_deref())
            .await
            .map_err(mcp_error)?;
        mcp_structured(item)
    }

    pub(super) async fn delete_workspace_impl(
        &self,
        Parameters(p): Parameters<DeleteWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        let service = workspace_service(self);
        let details = service
            .get_details(p.workspace_id)
            .await
            .map_err(mcp_error)?
            .ok_or_else(|| mcp_invalid("Workspace not found"))?;
        if !p.confirm || details.workspace.name != p.expected_name {
            return Err(mcp_invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        let deleted = service
            .delete_workspace(p.workspace_id)
            .await
            .map_err(mcp_error)?;
        if deleted.is_none() {
            return Err(mcp_invalid("Workspace not found"));
        }
        mcp_structured(json!({"deleted": true, "workspaceId": p.workspace_id}))
    }
}
