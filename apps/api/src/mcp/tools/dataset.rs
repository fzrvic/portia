use std::sync::Arc;

use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};

use super::super::{
    error::{invalid, mcp_error, structured},
    types::{DatasetCreateInput, DatasetUpdateInput, EntityDeleteInput},
    McpServer,
};

impl McpServer {
    fn dataset_service(&self) -> crate::application::DatasetApplicationService {
        crate::application::DatasetApplicationService::with_launcher(
            self.state.dataset_repo.clone(),
            self.state.lake_repo.clone(),
            self.state.dataset_job_repo.clone(),
            Arc::new(self.state.temporal.clone()),
        )
        .with_outbox(self.state.workflow_dispatch_outbox_repo.clone())
    }

    pub(super) async fn create_dataset_impl(
        &self,
        Parameters(p): Parameters<DatasetCreateInput>,
    ) -> Result<CallToolResult, McpError> {
        let job = self
            .dataset_service()
            .create_dataset(p.workspace_id, p.name, p.description, p.lake_table_ids)
            .await
            .map_err(invalid)?;
        structured(job)
    }

    pub(super) async fn update_dataset_impl(
        &self,
        Parameters(p): Parameters<DatasetUpdateInput>,
    ) -> Result<CallToolResult, McpError> {
        let job = self
            .dataset_service()
            .update_dataset(
                p.workspace_id,
                p.dataset_id,
                p.description,
                p.lake_table_ids,
            )
            .await
            .map_err(invalid)?;
        structured(job)
    }

    pub(super) async fn delete_dataset_impl(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let service = self.dataset_service();
        let dataset = service
            .find_dataset(p.workspace_id, p.id)
            .await
            .map_err(mcp_error)?
            .ok_or_else(|| invalid("Dataset not found"))?;
        if !p.confirm || dataset.name.as_str() != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        let job = service
            .delete_dataset(p.workspace_id, p.id)
            .await
            .map_err(invalid)?;
        structured(job)
    }
}
