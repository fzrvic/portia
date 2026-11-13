use std::collections::HashMap;
use std::sync::Arc;

use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use serde_json::json;

use crate::mcp::types::{EntityDeleteInput, LakeImportInput, SaveQueryInput};
use crate::mcp::McpServer;
use crate::shared::error::{mcp_error, mcp_invalid, mcp_structured};

use crate::modules::lake::service::LakeApplicationService;

fn lake_service(server: &McpServer) -> LakeApplicationService {
    LakeApplicationService::with_dependencies(
        server.state.lake_repo.clone(),
        server.state.dataset_repo.clone(),
        server.state.lake_job_repo.clone(),
        server.state.lake_catalog_manager.clone(),
        Arc::new(server.state.temporal.clone()),
        server.state.raw_repo.clone(),
        server.state.raw_storage.clone(),
        server.state.query_execution_repo.clone(),
        server.state.environment_repo.clone(),
        Some(server.state.lake_change_outbox_repo.clone()),
    )
    .with_workflow_outbox(server.state.workflow_dispatch_outbox_repo.clone())
}

impl McpServer {
    pub(super) async fn import_raw_files_to_lake_impl(
        &self,
        Parameters(p): Parameters<LakeImportInput>,
    ) -> Result<CallToolResult, McpError> {
        let mut table_names = HashMap::new();
        for (id, name) in p.table_names {
            table_names.insert(id, name);
        }
        let job = lake_service(self)
            .start_lake_import(p.workspace_id, p.raw_file_ids, table_names)
            .await
            .map_err(mcp_invalid)?;
        mcp_structured(job)
    }

    pub(super) async fn delete_lake_table_impl(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let service = lake_service(self);
        let item = service
            .find_table(p.workspace_id, p.id)
            .await
            .map_err(mcp_error)?
            .ok_or_else(|| mcp_invalid("Lake table not found"))?;
        if !p.confirm || item.name.as_str() != p.expected_name {
            return Err(mcp_invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        service
            .delete_table_and_drop_catalog(p.workspace_id, p.id)
            .await
            .map_err(mcp_error)?
            .map_err(mcp_invalid)?;
        mcp_structured(json!({"deleted": true, "lakeTableId": p.id}))
    }

    pub(super) async fn save_query_as_lake_table_impl(
        &self,
        Parameters(p): Parameters<SaveQueryInput>,
    ) -> Result<CallToolResult, McpError> {
        let target_dataset = if let Some(dataset_id) = p.dataset_id {
            Some(
                self.state
                    .dataset_repo
                    .find(p.workspace_id, dataset_id)
                    .await
                    .map_err(mcp_error)?
                    .ok_or_else(|| mcp_invalid("Dataset not found"))?,
            )
        } else {
            None
        };

        let lake_table = lake_service(self)
            .create_lake_table_from_query(p.workspace_id, p.name, p.execution_id)
            .await
            .map_err(mcp_invalid)?;

        let reconciliation_job = if let Some(mut dataset) = target_dataset {
            dataset.attach_table(lake_table.id);
            let dataset_service =
                crate::modules::datasets::DatasetApplicationService::with_launcher(
                    self.state.dataset_repo.clone(),
                    self.state.lake_repo.clone(),
                    self.state.dataset_job_repo.clone(),
                    Arc::new(self.state.temporal.clone()),
                )
                .with_outbox(self.state.workflow_dispatch_outbox_repo.clone());
            let table_ids = dataset.table_ids_vec();
            match dataset_service
                .update_dataset(p.workspace_id, dataset.id, dataset.description, table_ids)
                .await
            {
                Ok(job) => Some(job),
                Err(err) => return Err(mcp_error(err)),
            }
        } else {
            None
        };

        mcp_structured(json!({
            "lakeTable": lake_table,
            "reconciliationJob": reconciliation_job,
        }))
    }
}
