use std::sync::Arc;

use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};

use crate::mcp::types::{DatasetCreateInput, DatasetUpdateInput, EntityDeleteInput};
use crate::mcp::McpServer;
use crate::shared::error::{mcp_error, mcp_invalid, mcp_structured};

use crate::modules::datasets::service::DatasetApplicationService;

fn dataset_service(server: &McpServer) -> DatasetApplicationService {
    DatasetApplicationService::with_launcher(
        server.state.dataset_repo.clone(),
        server.state.lake_repo.clone(),
        server.state.dataset_job_repo.clone(),
        Arc::new(server.state.temporal.clone()),
    )
    .with_outbox(server.state.workflow_dispatch_outbox_repo.clone())
}

impl McpServer {
    pub(super) async fn create_dataset_impl(
        &self,
        Parameters(p): Parameters<DatasetCreateInput>,
    ) -> Result<CallToolResult, McpError> {
        let job = dataset_service(self)
            .create_dataset(p.workspace_id, p.name, p.description, p.lake_table_ids)
            .await
            .map_err(mcp_invalid)?;
        mcp_structured(job)
    }

    pub(super) async fn update_dataset_impl(
        &self,
        Parameters(p): Parameters<DatasetUpdateInput>,
    ) -> Result<CallToolResult, McpError> {
        let job = dataset_service(self)
            .update_dataset(
                p.workspace_id,
                p.dataset_id,
                p.description,
                p.lake_table_ids,
            )
            .await
            .map_err(mcp_invalid)?;
        mcp_structured(job)
    }

    pub(super) async fn delete_dataset_impl(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let service = dataset_service(self);
        let dataset = service
            .find_dataset(p.workspace_id, p.id)
            .await
            .map_err(mcp_error)?
            .ok_or_else(|| mcp_invalid("Dataset not found"))?;
        if !p.confirm || dataset.name.as_str() != p.expected_name {
            return Err(mcp_invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        let job = service
            .delete_dataset(p.workspace_id, p.id)
            .await
            .map_err(mcp_invalid)?;
        mcp_structured(job)
    }
}
