use std::path::Path;

use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use serde_json::json;
use uuid::Uuid;

use crate::services::raw;

use super::super::{
    error::{invalid, mcp_error, structured},
    types::{
        DriveImportInput, EntityDeleteInput, KaggleImportInput, KaggleSearchInput, UploadRawInput,
    },
    McpServer,
};

impl McpServer {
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

impl McpServer {
    pub(super) async fn search_kaggle_impl(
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

    pub(super) async fn import_kaggle_impl(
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

    pub(super) async fn import_google_drive_impl(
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

    pub(super) async fn upload_raw_file_impl(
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

    pub(super) async fn delete_raw_asset_impl(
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
}
