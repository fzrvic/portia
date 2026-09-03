use std::collections::HashMap;

use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use serde_json::json;
use std::sync::Arc;

use crate::application::LakeApplicationService;

use super::super::{
    error::{invalid, mcp_error, structured},
    types::{EntityDeleteInput, LakeImportInput, SaveQueryInput},
    McpServer,
};

impl McpServer {
    fn lake_service(&self) -> LakeApplicationService {
        LakeApplicationService::with_dependencies(
            self.state.lake_repo.clone(),
            self.state.dataset_repo.clone(),
            self.state.lake_job_repo.clone(),
            self.state.lake_catalog_manager.clone(),
            Arc::new(self.state.temporal.clone()),
            self.state.raw_repo.clone(),
            self.state.raw_storage.clone(),
            self.state.query_execution_repo.clone(),
            self.state.environment_repo.clone(),
            Some(self.state.lake_change_outbox_repo.clone()),
        )
        .with_workflow_outbox(self.state.workflow_dispatch_outbox_repo.clone())
    }

    pub(super) async fn import_raw_files_to_lake_impl(
        &self,
        Parameters(p): Parameters<LakeImportInput>,
    ) -> Result<CallToolResult, McpError> {
        let mut table_names = HashMap::new();
        for (id, name) in p.table_names {
            table_names.insert(id, name);
        }
        let job = self
            .lake_service()
            .start_lake_import(p.workspace_id, p.raw_file_ids, table_names)
            .await
            .map_err(invalid)?;
        structured(job)
    }

    pub(super) async fn delete_lake_table_impl(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let service = self.lake_service();
        let item = service
            .find_table(p.workspace_id, p.id)
            .await
            .map_err(mcp_error)?
            .ok_or_else(|| invalid("Lake table not found"))?;
        if !p.confirm || item.name.as_str() != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        service
            .delete_table_and_drop_catalog(p.workspace_id, p.id)
            .await
            .map_err(mcp_error)?
            .map_err(invalid)?;
        structured(json!({"deleted": true, "lakeTableId": p.id}))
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
                    .ok_or_else(|| invalid("Dataset not found"))?,
            )
        } else {
            None
        };

        let lake_table = self
            .lake_service()
            .create_lake_table_from_query(
                p.workspace_id,
                p.name,
                p.execution_id,
            )
            .await
            .map_err(invalid)?;

        let reconciliation_job = if let Some(mut dataset) = target_dataset {
            dataset.attach_table(lake_table.id);
            let dataset_service = crate::application::DatasetApplicationService::with_launcher(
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

        structured(json!({
            "lakeTable": lake_table,
            "reconciliationJob": reconciliation_job,
        }))
    }
}
