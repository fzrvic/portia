use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, ErrorData as McpError};
use serde_json::json;

use crate::mcp::types::{
    DriveImportInput, EntityDeleteInput, KaggleImportInput, KaggleSearchInput,
};
use crate::mcp::McpServer;
use crate::error::{mcp_error, mcp_invalid, mcp_structured};

use crate::raw_assets::service::RawAssetApplicationService;

fn raw_service(server: &McpServer) -> RawAssetApplicationService {
    RawAssetApplicationService::with_storage(
        server.state.raw_repo.clone(),
        server.state.lake_repo.clone(),
        server.state.raw_storage.clone(),
    )
}

impl McpServer {
    pub(super) async fn search_kaggle_impl(
        &self,
        Parameters(p): Parameters<KaggleSearchInput>,
    ) -> Result<CallToolResult, McpError> {
        if p.query.trim().len() < 2 {
            return Err(mcp_invalid("Search query must be at least two characters"));
        }
        mcp_structured(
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
            return Err(mcp_invalid("Kaggle license terms must be acknowledged"));
        }
        let default_name = p
            .file_name
            .rsplit_once('.')
            .map(|x| x.0)
            .unwrap_or(&p.file_name)
            .to_string();
        let name = crate::datasets::model::validate_name(&p.name.unwrap_or(default_name))
            .map_err(mcp_invalid)?;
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
        mcp_structured(job)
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
        let name = crate::datasets::model::validate_name(&p.name.unwrap_or(default_name))
            .map_err(mcp_invalid)?;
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
        mcp_structured(job)
    }

    pub(super) async fn delete_raw_asset_impl(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let service = raw_service(self);
        let item = service
            .find_asset(p.workspace_id, p.id)
            .await
            .map_err(mcp_error)?
            .ok_or_else(|| mcp_invalid("Raw asset not found"))?;
        if !p.confirm || item.original_file_name.as_str() != p.expected_name {
            return Err(mcp_invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        service
            .delete_asset_and_storage(p.workspace_id, p.id)
            .await
            .map_err(mcp_error)?
            .map_err(mcp_invalid)?;
        mcp_structured(json!({"deleted": true, "rawAssetId": p.id}))
    }
}

impl McpServer {
    pub(super) async fn import_url_impl(
        &self,
        p: crate::mcp::types::UrlImportInput,
    ) -> Result<CallToolResult, McpError> {
        use crate::raw_assets::url::{model::UrlImportRequest, service::SubmitUrlImportError};

        let job = self.state.url_imports.submit(p.workspace_id, UrlImportRequest {
            url: p.url,
            name: p.name,
            description: p.description,
            file_name: p.file_name,
        }).await.map_err(|error| match error {
            SubmitUrlImportError::InvalidInput(message) => mcp_invalid(message),
            SubmitUrlImportError::Disabled => mcp_error("URL imports are disabled"),
            SubmitUrlImportError::WorkspaceNotFound => mcp_error("Workspace not found"),
            SubmitUrlImportError::Persistence => mcp_error("Could not create URL import job"),
        })?;
        mcp_structured(job)
    }
}
