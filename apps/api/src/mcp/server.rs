use rmcp::{
    handler::server::{tool::ToolCallContext, ServerHandler},
    model::*,
    service::{RequestContext, RoleServer},
    tool_handler, ErrorData as McpError,
};
use serde_json::Value;
use uuid::Uuid;

use super::{
    error::{invalid, mcp_error},
    query, resources, tasks,
    types::ExecuteSqlInput,
    McpServer,
};

#[tool_handler(router = self.tool_router)]
impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().enable_resources().enable_tasks().build())
            .with_instructions("Use LearnSQL resources to discover IDs before invoking tools. SQL execution is read-only.")
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        if request.name == "execute_sql" {
            let input: ExecuteSqlInput =
                serde_json::from_value(Value::Object(request.arguments.unwrap_or_default()))
                    .map_err(|e| invalid(e.to_string()))?;
            if context
                .client_capabilities()
                .is_some_and(|c| c.supports_tasks())
            {
                return tasks::start_query_task(self, input)
                    .await
                    .map(CallToolResponse::Task);
            }
            let submitted = query::submit(self, input).await?;
            return query::wait_synchronously(self.state.query_execution_repo.clone(), submitted)
                .await
                .map(CallToolResponse::Complete);
        }
        let long_kind = match request.name.as_ref() {
            "import_kaggle" => Some("kaggle"),
            "import_google_drive" => Some("google-drive"),
            "import_raw_files_to_lake" => Some("lake-import"),
            "create_dataset" | "update_dataset" | "delete_dataset" => Some("dataset"),
            "start_dbt_materialization" => Some("dbt-materialization"),
            _ => None,
        };
        if long_kind.is_some()
            && !context
                .client_capabilities()
                .is_some_and(|c| c.supports_tasks())
        {
            return Err(invalid("This long-running tool requires MCP task support"));
        }
        let response = self
            .tool_router
            .call(ToolCallContext::new(self, request, context))
            .await?;
        if let Some(kind) = long_kind {
            let CallToolResponse::Complete(result) = response else {
                return Ok(response);
            };
            let value = result
                .structured_content
                .ok_or_else(|| mcp_error("Backend job result was not structured"))?;
            let workspace_id = value
                .get("workspace_id")
                .and_then(Value::as_str)
                .ok_or_else(|| mcp_error("Backend job has no workspace_id"))
                .and_then(|v| {
                    Uuid::parse_str(v).map_err(|_| mcp_error("Invalid backend workspace ID"))
                })?;
            let job_id = value
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| mcp_error("Backend job has no id"))
                .and_then(|v| {
                    Uuid::parse_str(v).map_err(|_| mcp_error("Invalid backend job ID"))
                })?;
            return tasks::start_backend_task(self, kind, workspace_id, job_id)
                .await
                .map(CallToolResponse::Task);
        }
        Ok(response)
    }

    async fn get_task(
        &self,
        request: GetTaskParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetTaskResult, McpError> {
        tasks::get_task(self, &request)
    }

    async fn cancel_task(
        &self,
        request: CancelTaskParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<(), McpError> {
        tasks::cancel_task(self, &request).await
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        Ok(resources::templates())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        Ok(resources::list())
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        resources::read(self, request.uri).await
    }
}
