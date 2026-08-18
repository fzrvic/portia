use rmcp::{model::CallToolResult, ErrorData as McpError};

pub(super) fn mcp_error(message: impl Into<String>) -> McpError {
    McpError::internal_error(message.into(), None)
}

pub(super) fn invalid(message: impl Into<String>) -> McpError {
    McpError::invalid_params(message.into(), None)
}

pub(super) fn structured<T: serde::Serialize>(value: T) -> Result<CallToolResult, McpError> {
    serde_json::to_value(value)
        .map(CallToolResult::structured)
        .map_err(|error| mcp_error(error.to_string()))
}
