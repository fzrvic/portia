use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use uuid::Uuid;

use super::super::{
    error::{invalid, mcp_error, structured},
    types::{DatasetCreateInput, DatasetUpdateInput, EntityDeleteInput},
    McpServer,
};

impl McpServer {
    pub(super) async fn create_dataset_impl(
        &self,
        Parameters(p): Parameters<DatasetCreateInput>,
    ) -> Result<CallToolResult, McpError> {
        let name = crate::services::dataset::validate_dataset_name(&p.name).map_err(invalid)?;
        let (_, job) = crate::routes::start_reconciliation(
            &self.state,
            p.workspace_id,
            Uuid::new_v4(),
            "CREATE",
            Some(name),
            p.description,
            p.lake_table_ids,
        )
        .await
        .map_err(|(_, e)| invalid(e))?;
        structured(job.0)
    }

    pub(super) async fn update_dataset_impl(
        &self,
        Parameters(p): Parameters<DatasetUpdateInput>,
    ) -> Result<CallToolResult, McpError> {
        let dataset = self
            .state
            .dataset_repo
            .find(p.workspace_id, p.dataset_id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Dataset not found"))?;
        let (_, job) = crate::routes::start_reconciliation(
            &self.state,
            p.workspace_id,
            p.dataset_id,
            "UPDATE",
            Some(dataset.name),
            p.description,
            p.lake_table_ids,
        )
        .await
        .map_err(|(_, e)| invalid(e))?;
        structured(job.0)
    }

    pub(super) async fn delete_dataset_impl(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let dataset = self
            .state
            .dataset_repo
            .find(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Dataset not found"))?;
        if !p.confirm || dataset.name != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        let (_, job) = crate::routes::start_reconciliation(
            &self.state,
            p.workspace_id,
            p.id,
            "DELETE",
            None,
            None,
            vec![],
        )
        .await
        .map_err(|(_, e)| invalid(e))?;
        structured(job.0)
    }
}
