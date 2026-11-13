use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};

use super::super::{
    types::{DatasetCreateInput, DatasetUpdateInput, EntityDeleteInput},
    McpServer,
};

impl McpServer {
    pub(super) async fn create_dataset_impl(
        &self,
        params: Parameters<DatasetCreateInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::datasets::mcp::create_dataset(self, params).await
    }

    pub(super) async fn update_dataset_impl(
        &self,
        params: Parameters<DatasetUpdateInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::datasets::mcp::update_dataset(self, params).await
    }

    pub(super) async fn delete_dataset_impl(
        &self,
        params: Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::datasets::mcp::delete_dataset(self, params).await
    }
}
