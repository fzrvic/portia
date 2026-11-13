use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};

use super::super::{
    types::{EntityDeleteInput, LakeImportInput, SaveQueryInput},
    McpServer,
};

impl McpServer {
    pub(super) async fn import_raw_files_to_lake_impl(
        &self,
        params: Parameters<LakeImportInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::lake::mcp::import_raw_files_to_lake(self, params).await
    }

    pub(super) async fn delete_lake_table_impl(
        &self,
        params: Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::lake::mcp::delete_lake_table(self, params).await
    }

    pub(super) async fn save_query_as_lake_table_impl(
        &self,
        params: Parameters<SaveQueryInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::lake::mcp::save_query_as_lake_table(self, params).await
    }
}
