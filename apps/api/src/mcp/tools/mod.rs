mod dataset;
mod environment;
mod lake;
mod raw;
mod workspace;

use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};

use super::{types::*, McpServer};

impl McpServer {
    pub(super) fn build_tool_router() -> ToolRouter<Self> {
        Self::tool_router()
    }
}

#[cfg(test)]
mod tests {
    use super::McpServer;

    #[test]
    fn tool_router_exposes_expected_tools() {
        let mut names = McpServer::tool_router()
            .list_all()
            .into_iter()
            .map(|tool| tool.name.into_owned())
            .collect::<Vec<_>>();
        names.sort();

        assert_eq!(
            names,
            [
                "create_dataset",
                "create_environment",
                "create_workspace",
                "delete_dataset",
                "delete_lake_table",
                "delete_raw_asset",
                "delete_workspace",
                "execute_sql",
                "import_google_drive",
                "import_kaggle",
                "import_raw_files_to_lake",
                "save_query_as_lake_table",
                "search_kaggle",
                "update_dataset",
            ]
        );
    }
}

#[tool_router]
impl McpServer {
    #[tool(description = "Create a LearnSQL workspace for the default user")]
    async fn create_workspace(
        &self,
        Parameters(p): Parameters<CreateWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        self.create_workspace_impl(Parameters(p)).await
    }

    #[tool(description = "Permanently delete a workspace; requires exact name confirmation")]
    async fn delete_workspace(
        &self,
        Parameters(p): Parameters<DeleteWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        self.delete_workspace_impl(Parameters(p)).await
    }

    #[tool(description = "Create a DuckDB or SQLite data environment")]
    async fn create_environment(
        &self,
        Parameters(p): Parameters<CreateEnvironmentInput>,
    ) -> Result<CallToolResult, McpError> {
        self.create_environment_impl(Parameters(p)).await
    }

    #[tool(description = "Execute read-only SQL as a durable MCP task")]
    async fn execute_sql(
        &self,
        Parameters(p): Parameters<ExecuteSqlInput>,
    ) -> Result<CallToolResult, McpError> {
        self.execute_sql_impl(Parameters(p)).await
    }

    #[tool(description = "Search configured Kaggle datasets")]
    async fn search_kaggle(
        &self,
        Parameters(p): Parameters<KaggleSearchInput>,
    ) -> Result<CallToolResult, McpError> {
        self.search_kaggle_impl(Parameters(p)).await
    }

    #[tool(description = "Start a durable Kaggle raw-data import")]
    async fn import_kaggle(
        &self,
        Parameters(p): Parameters<KaggleImportInput>,
    ) -> Result<CallToolResult, McpError> {
        self.import_kaggle_impl(Parameters(p)).await
    }

    #[tool(description = "Start a durable Google Drive raw-data import by file ID")]
    async fn import_google_drive(
        &self,
        Parameters(p): Parameters<DriveImportInput>,
    ) -> Result<CallToolResult, McpError> {
        self.import_google_drive_impl(Parameters(p)).await
    }

    #[tool(description = "Permanently delete a Raw asset; requires exact name confirmation")]
    async fn delete_raw_asset(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        self.delete_raw_asset_impl(Parameters(p)).await
    }

    #[tool(description = "Start a durable import of Raw files into Lake tables")]
    async fn import_raw_files_to_lake(
        &self,
        Parameters(p): Parameters<LakeImportInput>,
    ) -> Result<CallToolResult, McpError> {
        self.import_raw_files_to_lake_impl(Parameters(p)).await
    }

    #[tool(description = "Permanently delete a Lake table; requires exact name confirmation")]
    async fn delete_lake_table(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        self.delete_lake_table_impl(Parameters(p)).await
    }

    #[tool(
        description = "Save a completed editor query as a Lake table, optionally attaching it to a dataset"
    )]
    async fn save_query_as_lake_table(
        &self,
        Parameters(p): Parameters<SaveQueryInput>,
    ) -> Result<CallToolResult, McpError> {
        self.save_query_as_lake_table_impl(Parameters(p)).await
    }

    #[tool(description = "Create a dataset and start durable reconciliation")]
    async fn create_dataset(
        &self,
        Parameters(p): Parameters<DatasetCreateInput>,
    ) -> Result<CallToolResult, McpError> {
        self.create_dataset_impl(Parameters(p)).await
    }

    #[tool(description = "Update a dataset and start durable reconciliation")]
    async fn update_dataset(
        &self,
        Parameters(p): Parameters<DatasetUpdateInput>,
    ) -> Result<CallToolResult, McpError> {
        self.update_dataset_impl(Parameters(p)).await
    }

    #[tool(
        description = "Delete a dataset through durable reconciliation; requires exact name confirmation"
    )]
    async fn delete_dataset(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        self.delete_dataset_impl(Parameters(p)).await
    }
}
