use crate::job_status::JobStatus;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RecoveryMode {
    RetrySafe,
    Interrupt,
}
impl RecoveryMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RetrySafe => "RETRY_SAFE",
            Self::Interrupt => "INTERRUPT",
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalTask {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub kind: String,
    pub payload: serde_json::Value,
    pub status: JobStatus,
    pub checkpoint: serde_json::Value,
    pub result: Option<serde_json::Value>,
    pub error: Option<String>,
    pub attempts: u32,
    pub max_attempts: u32,
    pub cancel_requested: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}
impl LocalTask {
    pub fn validate_kind(kind: &str) -> Result<(), String> {
        if kind.is_empty() || kind.len() > 100 {
            return Err("Invalid local task kind".into());
        }
        Ok(())
    }
}
