use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use serde_json::json;

use crate::application::WorkspaceApplicationService;

use super::super::{
    error::{invalid, mcp_error, structured},
    types::{CreateWorkspaceInput, DeleteWorkspaceInput},
    McpServer,
};

impl McpServer {
    fn workspace_service(&self) -> WorkspaceApplicationService {
        WorkspaceApplicationService::with_dependencies(
            self.state.workspace_repo.clone(),
            self.state.workspace_cleaner.clone(),
            self.state.environment_repo.clone(),
            self.state.environment_database_provisioner.clone(),
        )
    }

    pub(super) async fn create_workspace_impl(
        &self,
        Parameters(p): Parameters<CreateWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = self
            .workspace_service()
            .create_workspace(&p.name, p.description.as_deref())
            .await
            .map_err(mcp_error)?;
        structured(item)
    }

    pub(super) async fn delete_workspace_impl(
        &self,
        Parameters(p): Parameters<DeleteWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        let service = self.workspace_service();
        let details = service
            .get_details(p.workspace_id)
            .await
            .map_err(mcp_error)?
            .ok_or_else(|| invalid("Workspace not found"))?;
        if !p.confirm || details.workspace.name != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        let deleted = service
            .delete_workspace(p.workspace_id)
            .await
            .map_err(mcp_error)?;
        if deleted.is_none() {
            return Err(invalid("Workspace not found"));
        }
        structured(json!({"deleted": true, "workspaceId": p.workspace_id}))
    }
}
