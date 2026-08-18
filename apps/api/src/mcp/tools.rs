use std::{collections::HashMap, path::Path};

use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde_json::json;
use uuid::Uuid;

use crate::{
    models::CreateEnvironmentReq,
    services::{lake, raw},
};

use super::{
    error::{invalid, mcp_error, structured},
    types::*,
    McpServer,
};

impl McpServer {
    pub(super) fn build_tool_router() -> ToolRouter<Self> {
        Self::tool_router()
    }

    fn checked_import_path(&self, value: &str) -> Result<std::path::PathBuf, McpError> {
        let root = self
            .import_root
            .as_ref()
            .ok_or_else(|| invalid("MCP_IMPORT_ROOT is not configured"))?;
        let root = root
            .canonicalize()
            .map_err(|e| invalid(format!("Invalid MCP_IMPORT_ROOT: {e}")))?;
        let source = Path::new(value)
            .canonicalize()
            .map_err(|e| invalid(format!("Invalid import path: {e}")))?;
        if !source.starts_with(&root) || !source.is_file() {
            return Err(invalid(
                "Import path must be a regular file under MCP_IMPORT_ROOT",
            ));
        }
        Ok(source)
    }
}

#[tool_router]
impl McpServer {
    #[tool(description = "Create a LearnSQL workspace for the default user")]
    async fn create_workspace(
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

    #[tool(description = "Permanently delete a workspace; requires exact name confirmation")]
    async fn delete_workspace(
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
        crate::services::object_storage::delete_prefix(&format!("lake/{}", p.workspace_id))
            .await
            .map_err(mcp_error)?;
        structured(json!({"deleted": true, "workspaceId": p.workspace_id}))
    }

    #[tool(description = "Create a DuckDB or SQLite data environment")]
    async fn create_environment(
        &self,
        Parameters(p): Parameters<CreateEnvironmentInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = self
            .state
            .environment_repo
            .create(
                p.workspace_id,
                CreateEnvironmentReq {
                    name: p.name,
                    provider_type: p.provider_type,
                    config: None,
                },
            )
            .await
            .map_err(mcp_error)?;
        structured(item)
    }

    #[tool(description = "Execute read-only SQL as a durable MCP task")]
    async fn execute_sql(
        &self,
        Parameters(_): Parameters<ExecuteSqlInput>,
    ) -> Result<CallToolResult, McpError> {
        Err(invalid(
            "This tool requires an MCP client that advertises task support",
        ))
    }

    #[tool(description = "Search configured Kaggle datasets")]
    async fn search_kaggle(
        &self,
        Parameters(p): Parameters<KaggleSearchInput>,
    ) -> Result<CallToolResult, McpError> {
        if p.query.trim().len() < 2 {
            return Err(invalid("Search query must be at least two characters"));
        }
        structured(
            self.state
                .kaggle_imports
                .search(p.query.trim())
                .await
                .map_err(mcp_error)?,
        )
    }

    #[tool(description = "Start a durable Kaggle raw-data import")]
    async fn import_kaggle(
        &self,
        Parameters(p): Parameters<KaggleImportInput>,
    ) -> Result<CallToolResult, McpError> {
        if !p.terms_acknowledged {
            return Err(invalid("Kaggle license terms must be acknowledged"));
        }
        let default_name = p
            .file_name
            .rsplit_once('.')
            .map(|x| x.0)
            .unwrap_or(&p.file_name)
            .to_string();
        let name = crate::services::dataset::validate_dataset_name(&p.name.unwrap_or(default_name))
            .map_err(invalid)?;
        let job = self
            .state
            .kaggle_imports
            .submit(
                p.workspace_id,
                p.dataset_ref,
                p.file_name,
                name,
                p.description,
            )
            .await
            .map_err(mcp_error)?;
        self.state
            .temporal
            .start_kaggle_import(crate::workflows::kaggle_import::KaggleImportInput {
                workspace_id: p.workspace_id,
                job_id: job.id,
                dataset_ref: job.dataset_ref.clone(),
                file_name: job.file_name.clone(),
                display_name: job.display_name.clone(),
                description: job.description.clone(),
                source_metadata: job.source_metadata.clone(),
                max_bytes: job.max_bytes as u64,
            })
            .await
            .map_err(mcp_error)?;
        structured(job)
    }

    #[tool(description = "Start a durable Google Drive raw-data import by file ID")]
    async fn import_google_drive(
        &self,
        Parameters(p): Parameters<DriveImportInput>,
    ) -> Result<CallToolResult, McpError> {
        let default_name = p
            .file_name
            .rsplit_once('.')
            .map(|x| x.0)
            .unwrap_or(&p.file_name)
            .to_string();
        let name = crate::services::dataset::validate_dataset_name(&p.name.unwrap_or(default_name))
            .map_err(invalid)?;
        let job = self
            .state
            .google_drive_imports
            .submit(p.workspace_id, p.file_id, name, p.description)
            .await
            .map_err(mcp_error)?;
        self.state
            .temporal
            .start_google_drive_import(
                crate::workflows::google_drive_import::GoogleDriveImportInput {
                    workspace_id: p.workspace_id,
                    job_id: job.id,
                    file_id: job.file_id.clone(),
                    file_name: job.file_name.clone(),
                    display_name: job.display_name.clone(),
                    description: job.description.clone(),
                    source_metadata: job.source_metadata.clone(),
                    max_bytes: job.max_bytes as u64,
                },
            )
            .await
            .map_err(mcp_error)?;
        structured(job)
    }

    #[tool(description = "Import an allowlisted server-side file into the Raw repository")]
    async fn upload_raw_file(
        &self,
        Parameters(p): Parameters<UploadRawInput>,
    ) -> Result<CallToolResult, McpError> {
        let source = self.checked_import_path(&p.path)?;
        let metadata = tokio::fs::metadata(&source)
            .await
            .map_err(|e| invalid(e.to_string()))?;
        if metadata.len() > raw::MAX_UPLOAD_BYTES as u64 {
            return Err(invalid("Raw upload exceeds 1 GiB"));
        }
        let file_name = source
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or_else(|| invalid("Invalid file name"))?
            .to_string();
        raw::safe_name(&file_name).map_err(invalid)?;
        let asset_id = Uuid::new_v4();
        let target = raw::original_path(asset_id, &file_name).map_err(invalid)?;
        tokio::fs::create_dir_all(target.parent().unwrap())
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        tokio::fs::copy(&source, &target)
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        let unpack = target.clone();
        tokio::task::spawn_blocking(move || raw::unpack_or_copy(asset_id, &unpack))
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(mcp_error)?;
        let files = tokio::task::spawn_blocking(move || raw::discover_raw_files(asset_id))
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(mcp_error)?;
        let item = self
            .state
            .raw_repo
            .create_raw_asset(
                asset_id,
                p.workspace_id,
                p.name,
                p.description,
                "MCP_PATH",
                source.to_string_lossy().into(),
                json!({}),
                files,
            )
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        raw::upload_asset(asset_id).await.map_err(mcp_error)?;
        let _ = tokio::fs::remove_dir_all(raw::raw_dir(asset_id)).await;
        structured(item)
    }

    #[tool(description = "Permanently delete a Raw asset; requires exact name confirmation")]
    async fn delete_raw_asset(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = self
            .state
            .raw_repo
            .find_raw_asset(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Raw asset not found"))?;
        if !p.confirm || item.name != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        self.state
            .raw_repo
            .delete_raw_asset(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(invalid)?;
        raw::delete_asset(p.id).await.map_err(mcp_error)?;
        structured(json!({"deleted": true, "rawAssetId": p.id}))
    }

    #[tool(description = "Start a durable import of Raw files into Lake tables")]
    async fn import_raw_files_to_lake(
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
                crate::services::dataset::validate_dataset_name(&name).map_err(invalid)?,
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

    #[tool(description = "Permanently delete a Lake table; requires exact name confirmation")]
    async fn delete_lake_table(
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

    #[tool(
        description = "Save a completed editor query as a Lake table, optionally attaching it to a dataset"
    )]
    async fn save_query_as_lake_table(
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

    #[tool(description = "Create a dataset and start durable reconciliation")]
    async fn create_dataset(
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

    #[tool(description = "Update a dataset and start durable reconciliation")]
    async fn update_dataset(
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

    #[tool(
        description = "Delete a dataset through durable reconciliation; requires exact name confirmation"
    )]
    async fn delete_dataset(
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
