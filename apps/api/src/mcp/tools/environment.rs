use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};

use super::super::{
    types::{CreateEnvironmentInput, ExecuteSqlInput},
    McpServer,
};

impl McpServer {
    pub(super) async fn create_environment_impl(
        &self,
        params: Parameters<CreateEnvironmentInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::environments::mcp::create_environment(self, params).await
    }

    pub(super) async fn execute_sql_impl(
        &self,
        params: Parameters<ExecuteSqlInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::environments::mcp::execute_sql(params).await
    }
}
