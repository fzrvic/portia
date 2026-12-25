mod dataset;
mod dbt;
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
    fn create_environment_schema_accepts_only_duckdb() {
        let tool = McpServer::tool_router()
            .list_all()
            .into_iter()
            .find(|tool| tool.name == "create_environment")
            .unwrap();
        let schema = serde_json::to_value(tool.input_schema).unwrap();
        // The generated provider definition and its enum are shared with validation.
        assert!(schema.to_string().contains("DUCKDB"));
        assert!(!schema.to_string().contains("SQLITE"));
        let input = serde_json::json!({"workspace_id": uuid::Uuid::new_v4(), "name": "legacy", "provider_type": "SQLITE"});
        assert!(
            serde_json::from_value::<crate::mcp::types::CreateEnvironmentInput>(input).is_err()
        );
    }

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
                "cancel_dbt_materialization",
                "create_dataset",
                "create_dbt_model",
                "create_dbt_project",
                "create_environment",
                "create_workspace",
                "delete_dataset",
                "delete_dbt_model",
                "delete_dbt_project",
                "delete_lake_table",
                "delete_raw_asset",
                "delete_workspace",
                "execute_sql",
                "get_dbt_materialization",
                "get_url_import_status",
                "import_google_drive",
                "import_kaggle",
                "import_raw_files_to_lake",
                "import_url",
                "save_query_as_lake_table",
                "search_kaggle",
                "start_dbt_materialization",
                "update_dataset",
                "update_dbt_model",
                "update_dbt_project",
            ]
        );
    }
}

#[tool_router]
impl McpServer {
    #[tool(description = "Create a Portia workspace for the default user")]
    async fn create_workspace(
        &self,
        Parameters(p): Parameters<CreateWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        self.create_workspace_impl(Parameters(p)).await
    }

    #[tool(description = "Create a versioned dbt project")]
    async fn create_dbt_project(
        &self,
        Parameters(p): Parameters<CreateDbtProjectInput>,
    ) -> Result<CallToolResult, McpError> {
        self.create_dbt_project_impl(Parameters(p)).await
    }
    #[tool(description = "Create a dbt SQL model")]
    async fn create_dbt_model(
        &self,
        Parameters(p): Parameters<DbtModelInput>,
    ) -> Result<CallToolResult, McpError> {
        self.create_dbt_model_impl(Parameters(p)).await
    }
    #[tool(description = "Permanently delete a dbt project; requires exact name confirmation")]
    async fn delete_dbt_project(
        &self,
        Parameters(p): Parameters<DeleteDbtProjectInput>,
    ) -> Result<CallToolResult, McpError> {
        self.delete_dbt_project_impl(Parameters(p)).await
    }
    #[tool(description = "Update a dbt SQL model")]
    async fn update_dbt_model(
        &self,
        Parameters(p): Parameters<DbtModelInput>,
    ) -> Result<CallToolResult, McpError> {
        self.update_dbt_model_impl(Parameters(p)).await
    }
    #[tool(description = "Update dbt project metadata")]
    async fn update_dbt_project(
        &self,
        Parameters(p): Parameters<UpdateDbtProjectInput>,
    ) -> Result<CallToolResult, McpError> {
        self.update_dbt_project_impl(Parameters(p)).await
    }
    #[tool(description = "Permanently delete a dbt SQL model; requires exact name confirmation")]
    async fn delete_dbt_model(
        &self,
        Parameters(p): Parameters<DeleteDbtModelInput>,
    ) -> Result<CallToolResult, McpError> {
        self.delete_dbt_model_impl(Parameters(p)).await
    }

    #[tool(description = "Start a durable materialization of one dbt SQL model")]
    async fn start_dbt_materialization(
        &self,
        Parameters(p): Parameters<StartDbtMaterializationInput>,
    ) -> Result<CallToolResult, McpError> {
        self.start_dbt_materialization_impl(Parameters(p)).await
    }
    #[tool(description = "Cancel an active dbt materialization")]
    async fn cancel_dbt_materialization(
        &self,
        Parameters(p): Parameters<CancelDbtMaterializationInput>,
    ) -> Result<CallToolResult, McpError> {
        self.cancel_dbt_materialization_impl(Parameters(p)).await
    }

    #[tool(description = "Get the status and artifacts of a dbt materialization run")]
    async fn get_dbt_materialization(
        &self,
        Parameters(p): Parameters<GetDbtMaterializationInput>,
    ) -> Result<CallToolResult, McpError> {
        self.get_dbt_materialization_impl(Parameters(p)).await
    }

    #[tool(description = "Permanently delete a workspace; requires exact name confirmation")]
    async fn delete_workspace(
        &self,
        Parameters(p): Parameters<DeleteWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        self.delete_workspace_impl(Parameters(p)).await
    }

    #[tool(description = "Create a DuckDB data environment")]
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

    #[tool(description = "Start a durable Raw import from a public HTTP or HTTPS file URL")]
    async fn import_url(
        &self,
        Parameters(p): Parameters<UrlImportInput>,
    ) -> Result<CallToolResult, McpError> {
        self.import_url_impl(p).await
    }

    #[tool(description = "Read the current state of a URL import in a workspace")]
    async fn get_url_import_status(
        &self,
        Parameters(p): Parameters<UrlImportStatusInput>,
    ) -> Result<CallToolResult, McpError> {
        let job = self.state.url_imports.status(p.workspace_id, p.job_id)
            .await
            .map_err(crate::error::mcp_error)?
            .ok_or_else(|| crate::error::mcp_error("URL import job not found"))?;
        crate::error::mcp_structured(job)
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
