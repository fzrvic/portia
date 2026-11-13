use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};

use super::super::{
    types::{CreateWorkspaceInput, DeleteWorkspaceInput},
    McpServer,
};

impl McpServer {
    pub(super) async fn create_workspace_impl(
        &self,
        params: Parameters<CreateWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::workspaces::mcp::create_workspace(self, params).await
    }

    pub(super) async fn delete_workspace_impl(
        &self,
        params: Parameters<DeleteWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::workspaces::mcp::delete_workspace(self, params).await
    }
}
