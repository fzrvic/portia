use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};

use super::super::{
    types::{DriveImportInput, EntityDeleteInput, KaggleImportInput, KaggleSearchInput},
    McpServer,
};

impl McpServer {
    pub(super) async fn search_kaggle_impl(
        &self,
        params: Parameters<KaggleSearchInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::raw_assets::mcp::search_kaggle(self, params).await
    }

    pub(super) async fn import_kaggle_impl(
        &self,
        params: Parameters<KaggleImportInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::raw_assets::mcp::import_kaggle(self, params).await
    }

    pub(super) async fn import_google_drive_impl(
        &self,
        params: Parameters<DriveImportInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::raw_assets::mcp::import_google_drive(self, params).await
    }

    pub(super) async fn delete_raw_asset_impl(
        &self,
        params: Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        crate::modules::raw_assets::mcp::delete_raw_asset(self, params).await
    }
}
