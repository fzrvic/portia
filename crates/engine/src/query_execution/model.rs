use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryOutput {
    pub columns: Vec<String>,
    pub rows: Vec<serde_json::Value>,
    pub execution_time_ms: f64,
    pub row_count: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueryEngineError {
    pub message: String,
    pub execution_time_ms: f64,
}

impl QueryEngineError {
    pub fn new(message: impl Into<String>, execution_time_ms: f64) -> Self {
        Self {
            message: message.into(),
            execution_time_ms,
        }
    }
}

impl std::fmt::Display for QueryEngineError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}
