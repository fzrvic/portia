use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use serde_json::json;

use crate::infrastructure::{duckdb::lake, storage::raw};

use super::super::{
    error::{invalid, mcp_error, structured},
    types::{CreateWorkspaceInput, DeleteWorkspaceInput},
    McpServer,
};

impl McpServer {
    pub(super) async fn create_workspace_impl(
        &self,
        Parameters(p): Parameters<CreateWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = self
            .state
            .workspace_repo
            .create_for_default_user(&p.name, p.description.as_deref())
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| mcp_error("No default user found"))?;
        structured(item)
    }

    pub(super) async fn delete_workspace_impl(
        &self,
        Parameters(p): Parameters<DeleteWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        let details = self
            .state
            .workspace_repo
            .details(p.workspace_id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Workspace not found"))?;
        if !p.confirm || details.workspace.name != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        let files = self
            .state
            .workspace_repo
            .delete(p.workspace_id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Workspace not found"))?;
        for asset_id in files.raw_asset_ids {
            raw::delete_asset(asset_id).await.map_err(mcp_error)?;
        }
        for environment_id in files.environment_ids {
            let _ = tokio::fs::remove_dir_all(format!("./data/env_storage/{environment_id}")).await;
        }
        let lake_dir = lake::lake_catalog(p.workspace_id)
            .parent()
            .expect("lake workspace directory")
            .to_owned();
        let _ = tokio::fs::remove_dir_all(lake_dir).await;
        crate::infrastructure::storage::object_storage::delete_prefix(&format!(
            "lake/{}",
            p.workspace_id
        ))
        .await
        .map_err(mcp_error)?;
        structured(json!({"deleted": true, "workspaceId": p.workspace_id}))
    }
}
