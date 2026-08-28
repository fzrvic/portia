use std::{collections::HashMap, path::Path};

use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use serde_json::json;
use uuid::Uuid;

use crate::infrastructure::duckdb::lake;

use super::super::{
    error::{invalid, mcp_error, structured},
    types::{EntityDeleteInput, LakeImportInput, SaveQueryInput},
    McpServer,
};

impl McpServer {
    pub(super) async fn import_raw_files_to_lake_impl(
        &self,
        Parameters(p): Parameters<LakeImportInput>,
    ) -> Result<CallToolResult, McpError> {
        if p.raw_file_ids.is_empty() {
            return Err(invalid("Select at least one Raw file"));
        }
        let files = self
            .state
            .raw_repo
            .get_raw_files_by_ids(p.workspace_id, &p.raw_file_ids)
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        if files.len() != p.raw_file_ids.len() {
            return Err(invalid("A selected Raw file was not found"));
        }
        let mut names = HashMap::new();
        for file in files {
            let default = Path::new(&file.relative_path)
                .file_stem()
                .and_then(|v| v.to_str())
                .unwrap_or("table")
                .to_string();
            let name = p.table_names.get(&file.id).cloned().unwrap_or(default);
            names.insert(
                file.id,
                crate::domain::datasets::validate_name(&name).map_err(invalid)?,
            );
        }
        let id = Uuid::new_v4();
        let job = self
            .state
            .lake_job_repo
            .create_lake_import_job(
                id,
                p.workspace_id,
                format!("lake-import-{id}"),
                p.raw_file_ids,
                names,
            )
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        self.state
            .temporal
            .start_lake_ingestion(crate::workflows::lake_ingestion::LakeIngestionInput {
                job_id: id,
                workspace_id: p.workspace_id,
            })
            .await
            .map_err(mcp_error)?;
        structured(job)
    }

    pub(super) async fn delete_lake_table_impl(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = self
            .state
            .lake_repo
            .find_lake_table(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Lake table not found"))?;
        if !p.confirm || item.name != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        self.state
            .lake_repo
            .delete_lake_table(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(invalid)?;
        let name = item.name;
        tokio::task::spawn_blocking(move || lake::drop_lake_table(p.workspace_id, &name))
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(mcp_error)?;
        structured(json!({"deleted": true, "lakeTableId": p.id}))
    }

    pub(super) async fn save_query_as_lake_table_impl(
        &self,
        Parameters(p): Parameters<SaveQueryInput>,
    ) -> Result<CallToolResult, McpError> {
        let response = crate::routes::lake::create_table_from_query(
            axum::extract::State(self.state.clone()),
            axum::extract::Path(p.workspace_id),
            axum::Json(crate::models::CreateLakeTableFromQueryReq {
                name: p.name,
                execution_id: p.execution_id,
                dataset_id: p.dataset_id,
            }),
        )
        .await
        .map_err(|(_, message)| invalid(message))?;
        structured(response.0)
    }
}
